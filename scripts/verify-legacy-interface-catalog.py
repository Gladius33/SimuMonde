#!/usr/bin/env python3
"""Verify the bounded historical interface inventory; never import a user's save."""

import argparse
import csv
import hashlib
import io
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import zipfile

REFERENCE = "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab"
MAX_ARCHIVE_BYTES = 2 * 1024 * 1024
PREFIX = "SimuMonde-v0.4.126/"
CATALOG = Path(__file__).resolve().parents[1] / "docs" / "legacy-interface-catalog.tsv"
NODE = r"""
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
const source = await readFile('outils/backend.mjs', 'utf8');
const { createSimulationBackend } = await import('./outils/backend.mjs');
const service = await createSimulationBackend({
  count: 4, seed: 7341, startClock: false, savePath: 'synthetic.json'
});
const base = new URL(service.url);
assert.equal(base.hostname, '127.0.0.1');
const request = (path, init = {}) =>
  fetch(new URL(path, base), { ...init, redirect: 'error', signal: AbortSignal.timeout(3000) });
const auth = { authorization: `Bearer ${service.token}` };
const routes = [...new Set([...source.matchAll(/url\.pathname===['"](\/api\/v1\/[a-z-]+)['"]/g)]
  .map(match => match[1]))].sort();
const posts = ['/api/v1/save', '/api/v1/command'];
const rows = [];
const collect = (category, keys) => keys.forEach(key => rows.push([category, key]));
try {
  assert(posts.every(route => routes.includes(route)));
  for (const route of routes.filter(route => !posts.includes(route))) {
    const query = route.startsWith('/api/v1/liquidation-') ? '?firm=1' : '';
    const response = await request(route + query);
    assert.equal(response.status, 200);
    assert.match(response.headers.get('content-type'), /^application\/json(?:;|$)/);
    const data = await response.json();
    if (route === '/api/v1/schema') {
      assert.equal(data.version, 1);
      assert.equal(data.idempotency.requiresPersistence, true);
      assert.equal(data.idempotency.header, 'Idempotency-Key');
      assert(data.idempotency.commands.every(command => data.commands.includes(command)));
      collect('command', data.commands);
      collect('durable_command', data.idempotency.commands);
    }
    collect('http', [`GET ${route}`]);
  }
  for (const route of posts) {
    const response = await request(route, { method: 'POST' });
    assert.equal(response.status, 401);
    await response.body.cancel();
    collect('http', [`POST ${route}`]);
  }
  const save = async mode => {
    const response = await request('/api/v1/save', { method: 'POST', headers: auth });
    assert.equal(response.status, 200);
    assert.equal((await response.json()).mode, mode);
  };
  await save('checkpoint');
  const checkpoint = async () => JSON.parse(await readFile('synthetic.json', 'utf8'));
  const central = await checkpoint();
  assert.equal(central.v, 3);
  assert(!Object.hasOwn(central, 'extraMarketAccounts'));
  const world = service.world();
  const bare = world.serialize();
  assert(!Object.hasOwn(bare, 'commandReceipts'));
  collect('world_v3_field', Object.keys(bare));
  collect('world_v3_column', Object.keys(bare.arrays));
  assert(Object.values(bare.arrays).every(column =>
    Array.isArray(column) && column.length >= 4 && column.every(Number.isFinite)));
  world.openMarketAccount('market-east');
  const regional = world.serialize();
  assert(Object.hasOwn(regional, 'extraMarketAccounts'));
  collect('world_v3_field', Object.keys(regional).filter(key => !Object.hasOwn(bare, key)));
  collect('backend_checkpoint_field', Object.keys(central).filter(key => !Object.hasOwn(bare, key)));
  const response = await request('/api/v1/command', {
    method: 'POST', headers: { ...auth, 'content-type': 'application/json' },
    body: JSON.stringify({ type: 'pause' })
  });
  assert.equal(response.status, 200);
  assert.equal((await response.json()).ok, true);
  await save('delta');
  const journal = (await readFile('synthetic.json.journal', 'utf8')).trimEnd();
  assert(!journal.includes('\n'));
  const entry = JSON.parse(journal);
  assert.equal(entry.seq, 1);
  assert.equal(entry.delta.fields.paused, true);
  collect('journal_entry_field', Object.keys(entry));
  collect('journal_delta_field', Object.keys(entry.delta));
} finally {
  await service.close();
}
process.stdout.write(JSON.stringify(rows));
"""


def catalog(path):
    with path.open(encoding="utf-8", newline="") as stream:
        reader = csv.reader(stream, delimiter="\t")
        if next(reader, None) != ["category", "name", "disposition", "decision"]:
            raise ValueError("invalid catalog header")
        rows = {}
        for row in reader:
            if len(row) != 4:
                raise ValueError(f"invalid catalog row {reader.line_num}")
            category, name, disposition, decision = row
            if (not re.fullmatch(r"[a-z0-9_]+", category)
                    or not re.fullmatch(r"[A-Za-z0-9_ /-]+", name)
                    or disposition not in {"projected", "different", "unsupported"}
                    or not decision.strip()):
                raise ValueError(f"invalid decision at catalog row {reader.line_num}")
            if (category, name) in rows:
                raise ValueError(f"duplicate catalog row {reader.line_num}")
            rows[category, name] = disposition
        return rows


def observe(path, node):
    with path.open("rb") as stream:
        data = stream.read(MAX_ARCHIVE_BYTES + 1)
    if len(data) > MAX_ARCHIVE_BYTES or hashlib.sha256(data).hexdigest() != REFERENCE:
        raise ValueError("archive does not match pinned v0.4.126 SHA-256")
    with zipfile.ZipFile(io.BytesIO(data)) as archive, tempfile.TemporaryDirectory(
        prefix="simumonde-legacy-interface-"
    ) as directory:
        extracted = set()
        for member in archive.infolist():
            if not member.filename.startswith(PREFIX):
                continue
            relative = member.filename[len(PREFIX):]
            if not re.fullmatch(r"(?:src|outils)/[a-z][a-z0-9-]*\.mjs", relative):
                continue
            if relative in extracted or member.file_size > 256 * 1024:
                raise ValueError("invalid historical module inventory")
            extracted.add(relative)
            target = Path(directory, relative)
            target.parent.mkdir(exist_ok=True)
            target.write_bytes(archive.read(member))
        node_path = Path(node)
        if node_path.parent != Path(".") or node.startswith("."):
            node = str(node_path.resolve())
        result = subprocess.run(
            [node, "--input-type=module", "-e", NODE], cwd=directory,
            capture_output=True, timeout=20, check=False,
            env={key: value for key, value in os.environ.items()
                 if not key.upper().startswith("NODE_")},
        )
        if result.returncode or len(result.stdout) > 32768:
            raise ValueError("historical runtime probe failed (Node.js 24 and loopback required)")
        rows = [tuple(row) for row in json.loads(result.stdout)]
        if len(set(rows)) != len(rows):
            raise ValueError("historical runtime reported duplicate inventory keys")
        return set(rows)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--catalog", type=Path, default=CATALOG)
    parser.add_argument("--node", default="node", help="Node.js 24 executable")
    args = parser.parse_args()
    try:
        expected = catalog(args.catalog)
        observed = observe(args.archive, args.node)
        missing = sorted(observed - expected.keys())
        extra = sorted(expected.keys() - observed)
        if missing or extra:
            print(json.dumps({"missing_decisions": missing, "unobserved_decisions": extra}),
                  file=sys.stderr)
            return 2
        counts = {category: sum(1 for c, _ in observed if c == category)
                  for category in sorted({c for c, _ in observed})}
        print(json.dumps({"status": "catalog_matches", "reference": "v0.4.126",
                          "counts": counts, "rust_behavior_verified": False}, sort_keys=True))
        return 0
    except (OSError, ValueError, subprocess.TimeoutExpired, zipfile.BadZipFile) as error:
        print(f"legacy interface audit: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
