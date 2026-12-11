#!/usr/bin/env python3
"""Exercise real archived compaction and resumed writing on disposable synthetic data."""

import argparse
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

ARCHIVE_SHA256 = "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab"
MAX_ARCHIVE = 2 * 1024 * 1024
PREFIX = "SimuMonde-v0.4.126/"
HERE = Path(__file__).resolve().parent
NODE = r"""
import assert from 'node:assert/strict';
import { readFile, writeFile } from 'node:fs/promises';
import { openPersistence } from './outils/persistence.mjs';
import { lockSave } from './outils/save-lock.mjs';
import { World } from './src/core.mjs';
const world = new World(4, 7341);
const path = 'world.json';
const lease = await lockSave(path);
try {
  const persist = await openPersistence(path, {
    compactAfter: 1,
    onPhase: phase => {
      if (phase === 'checkpoint-synced') throw Error('witness checkpoint boundary');
    }
  });
  assert.equal((await persist.save(world.serialize())).mode, 'checkpoint');
  await writeFile('predecessor.json', await readFile(path), {flag: 'wx'});
  for(let i=0;i<7;i++) world.step();
  await assert.rejects(persist.save(world.serialize()), /witness checkpoint boundary/);
  lease.assertHeld();
} finally { await lease.close(); }
"""
RESUME = r"""
import assert from 'node:assert/strict';
import { writeFile } from 'node:fs/promises';
import { openPersistence } from './outils/persistence.mjs';
import { lockSave } from './outils/save-lock.mjs';
import { World } from './src/core.mjs';
const [path, output, pattern] = process.argv.slice(1);
assert(pattern === 'split' || pattern === 'single');
const lease = await lockSave(path);
try {
  const persist = await openPersistence(path);
  assert.equal(persist.state.tickCount, 7);
  const world = World.deserialize(persist.state);
  for(const steps of pattern === 'split' ? [2,3] : [5]) {
    for(let i=0;i<steps;i++) world.step();
    assert.equal((await persist.save(world.serialize())).mode, 'delta');
  }
  await writeFile(output, JSON.stringify(world.serialize()), {flag:'wx'});
  lease.assertHeld();
} finally { await lease.close(); }
"""


def extract(archive, directory):
    with archive.open("rb") as stream:
        raw = stream.read(MAX_ARCHIVE + 1)
    if len(raw) > MAX_ARCHIVE or hashlib.sha256(raw).hexdigest() != ARCHIVE_SHA256:
        raise ValueError("archive does not match the pinned original")
    with zipfile.ZipFile(io.BytesIO(raw)) as z:
        extracted = set()
        for member in z.infolist():
            if not member.filename.startswith(PREFIX):
                continue
            path = member.filename[len(PREFIX):]
            if not re.fullmatch(r"(?:src|outils)/[a-z][a-z0-9-]*\.mjs", path):
                continue
            if path in extracted or member.file_size > 256 * 1024:
                raise ValueError("invalid bounded archive member set")
            extracted.add(path)
            destination = directory / path
            destination.parent.mkdir(exist_ok=True)
            with destination.open("xb") as stream:
                stream.write(z.read(member))
    if not {"src/core.mjs", "outils/persistence.mjs", "outils/save-lock.mjs"} <= extracted:
        raise ValueError("missing archived source modules")


def run(directory, command):
    env = {key: value for key, value in os.environ.items()
           if not key.upper().startswith(("NODE_", "PYTHON"))}
    return subprocess.run(command, cwd=directory, env=env, capture_output=True, timeout=20)


def checked(directory, command):
    result = run(directory, command)
    if result.returncode:
        raise ValueError("archived producer or verification refused the test capture")
    return result.stdout


def digest(path):
    with path.open("rb") as stream:
        raw = stream.read(MAX_ARCHIVE + 1)
    if len(raw) > MAX_ARCHIVE:
        raise ValueError("test capture exceeded its bound")
    return hashlib.sha256(raw).hexdigest()


def write_pins(path, mode, measures, count):
    payload = {"schema": "simumonde-legacy-journal-pins-v1", "evidence": mode,
               "records": count, "sha256": {key: digest(value) for key, value in measures.items()}}
    path.write_text(json.dumps(payload, sort_keys=True), encoding="ascii")


def audit(archive, node, native_clock=None):
    version = checked(Path.cwd(), [node, "--version"]).decode("ascii").strip()
    if not re.fullmatch(r"v24\.\d+\.\d+", version):
        raise ValueError("Node.js 24 required for archived evidence")
    with tempfile.TemporaryDirectory(prefix="simumonde-archived-resume-") as work:
        root = Path(work)
        extract(archive, root)
        checked(root, [node, "--input-type=module", "-e", NODE])
        base = root / "world.json"
        journal = root / "world.json.journal"
        intent = root / "world.json.compact"
        predecessor = root / "predecessor.json"
        before = root / "trusted-cut-pins.json"
        snapshot = root / "writer-output.json"
        after = root / "trusted-resumed-pins.json"
        handoff = root / "rotation.bin"
        write_pins(before, "verified_published_successor",
                   {"base": base, "journal": journal, "intent": intent,
                    "predecessor": predecessor, "materialized": base}, 1)
        checked(root, [sys.executable, "-B", HERE / "legacy-clock-rotation.py", base,
                       "--mode", "successor-with-predecessor", "--capture-pins", before,
                       "--legacy-journal", journal, "--legacy-compaction-intent", intent,
                       "--legacy-compaction-predecessor", predecessor, "--output-handoff", handoff])
        checked(root, [node, "--input-type=module", "-e", RESUME, base.name, snapshot.name, "split"])
        if intent.exists():
            raise ValueError("archived restart left the rotation pending")
        write_pins(after, "verified_frozen_pair",
                   {"base": base, "journal": journal, "materialized": snapshot}, 2)
        args = [sys.executable, "-B", HERE / "legacy-resumed-clock.py", base,
                "--preclear-handoff", handoff, "--preclear-handoff-sha256", digest(handoff),
                "--before-pins", before, "--after-pins", after]
        report = json.loads(checked(root, args))
        if (report["previous_world_tick"], report["world_tick"], report["resumed_records"]) != (7, 12, 2):
            raise ValueError("unexpected actual archived forward frontier")
        if report["resumed_materialized_sha256"] != digest(snapshot):
            raise ValueError("independent archived producer output did not match replay")
        first = root / "original-transfer.bin"
        checked(root, args + ["--export-clock-transfer", first])
        alternate = root / "alternate.json"
        alternate.write_bytes(base.read_bytes())
        alternate_snapshot = root / "alternate-writer-output.json"
        checked(root, [node, "--input-type=module", "-e", RESUME, alternate.name,
                       alternate_snapshot.name, "single"])
        alt_journal = root / "alternate.json.journal"
        alt_pins = root / "trusted-alternate-pins.json"
        write_pins(alt_pins, "verified_frozen_pair",
                   {"base": alternate, "journal": alt_journal, "materialized": alternate_snapshot}, 1)
        alt_args = list(args)
        alt_args[3], alt_args[-1] = alternate, alt_pins
        alt = json.loads(checked(root, alt_args))
        if (alt["world_tick"], alt["resumed_records"]) != (12, 1):
            raise ValueError("unexpected alternate archived forward frontier")
        if (alt["resumed_materialized_sha256"] != report["resumed_materialized_sha256"] or
                alt["resumed_journal_sha256"] == report["resumed_journal_sha256"]):
            raise ValueError("archived alternate must have identical bytes but distinct journal")
        wrong = run(root, alt_args + ["--verify-clock-transfer", first])
        if (wrong.returncode, wrong.stdout) != (2, b""):
            raise ValueError("same-state archived branch substitution was not refused")
        native = None
        if native_clock is not None:
            sources = [base, journal, predecessor, before, after, handoff, snapshot, first,
                       alternate, alt_journal, alt_pins, alternate_snapshot]
            before_hashes = [digest(path) for path in sources]
            output = root / "native-clock"
            result = json.loads(checked(root, args + ["--verify-clock-transfer", first,
                                                    "--materialize-verified-clock", output]))
            if result["native_fresh_checkpoint_sha256"] != digest(output):
                raise ValueError("published native checkpoint differs from the verified result")
            status = json.loads(checked(root, [native_clock, "status", output]))
            if status["counters"]["ticks"] != 0:
                raise ValueError("fresh clock unexpectedly inherited archived ticks")
            checked(root, [native_clock, "advance", output, "archived-resumed-audit", "100"])
            if json.loads(checked(root, [native_clock, "status", output]))["counters"]["ticks"] != 1:
                raise ValueError("native clock did not advance exactly one neutral step")
            if before_hashes != [digest(path) for path in sources]:
                raise ValueError("a source capture was modified by verification")
            native = {"fresh_tick": 0, "advanced_tick": 1, "source_captures_unchanged": True}
        return {"schema": "simumonde-archived-resumed-clock-witness-v1",
                "archive_sha256": ARCHIVE_SHA256, "node": version,
                "archived_ticks": [7, 9, 12], "resumed_records": 2,
                "archived_writer_and_reopen_used": True, "materialized_matches_writer": True,
                "same_bytes_different_archived_chain_refused": True,
                "world_state_migrated": False, "native_clock_started_or_advanced": native is not None,
                "native_check": native}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--node", default="node")
    parser.add_argument("--native-clock", type=Path, help="trusted locally built neutral Rust clock")
    args = parser.parse_args()
    node = str(Path(args.node).resolve()) if "/" in args.node else args.node
    try:
        result = audit(args.archive.resolve(), node, args.native_clock.resolve() if args.native_clock else None)
    except (OSError, ValueError, KeyError, zipfile.BadZipFile, subprocess.TimeoutExpired) as exc:
        parser.exit(2, f"archived clock witness refused: {exc}\n")
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
