"""Archived journal provenance and fail-closed native joined projection."""

import hashlib
import io
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import unittest
import zipfile

SCRIPT = Path(__file__).resolve().parents[1] / "import-legacy-economy.py"
PINNED_HASH = "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab"
MAX_ARCHIVE = 2 * 1024 * 1024


def call(*args):
    return subprocess.run(list(map(str, args)), capture_output=True, timeout=30, check=False)


class JournalGuard(unittest.TestCase):
    def test_unresolved_sibling_or_intent_does_not_invoke_native_engine(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            base = root / "world.json"
            base.write_bytes(b'{"v":3}')
            journal = root / "world.json.journal"
            journal.write_bytes(b"")
            options = (sys.executable, SCRIPT, base, "--engine", root / "unavailable-engine",
                       "--check-regional-town", "--known-layout", "v0.4.126-central",
                       "--fresh-local-counters")
            for marker, reason in ((None, "--legacy-journal"),
                                   (root / "world.json.compact", "compaction intent")):
                if marker is not None:
                    marker.write_bytes(b"{}")
                refused = call(*options)
                self.assertEqual(refused.returncode, 2, refused.stderr)
                result = json.loads(refused.stdout)
                self.assertEqual(result["status"], "incompatible")
                self.assertEqual(result["stage"], "journal_validation")
                self.assertIn(reason, result["reason"])
            self.assertEqual(base.read_bytes(), b'{"v":3}')
            self.assertEqual(journal.read_bytes(), b"")


@unittest.skipUnless(
    all(os.environ.get(key) for key in ("SIMUMONDE_REFERENCE_ZIP",
                                       "SIMUMONDE_LEGACY_IMPORT_BIN",
                                       "SIMUMONDE_REGIONAL_TOWN_BIN")),
    "private pinned archive and actual native CLI binaries required",
)
class ArchivedJournalImport(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.engine = Path(os.environ["SIMUMONDE_LEGACY_IMPORT_BIN"]).resolve()
        self.town = Path(os.environ["SIMUMONDE_REGIONAL_TOWN_BIN"]).resolve()
        with Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]).open("rb") as file:
            data = file.read(MAX_ARCHIVE + 1)
        self.assertLessEqual(len(data), MAX_ARCHIVE)
        self.assertEqual(hashlib.sha256(data).hexdigest(), PINNED_HASH)
        with zipfile.ZipFile(io.BytesIO(data)) as archive:
            for name in archive.namelist():
                match = re.fullmatch(r"SimuMonde-v0\.4\.126/((?:src|outils)/[a-z][a-z0-9-]*\.mjs)", name)
                if match:
                    target = self.root / match[1]
                    target.parent.mkdir(exist_ok=True)
                    target.write_bytes(archive.read(name))
        subprocess.run(
            ["node", "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {createSimulationBackend} from './outils/backend.mjs';
                const backend = await createSimulationBackend({
                    count: 6, seed: 7341, startClock: false, savePath: 'base.json'
                });
                try {
                    const base = new URL(backend.url);
                    assert.equal(base.hostname, '127.0.0.1');
                    const world = backend.world();
                    const send = async body => {
                        const reply = await fetch(new URL('/api/v1/command', base), {
                            method: 'POST', redirect: 'error', signal: AbortSignal.timeout(3000),
                            headers: {authorization: 'Bearer ' + backend.token,
                                      'content-type': 'application/json'},
                            body: JSON.stringify(body)
                        });
                        assert.equal(reply.status, 200);
                        assert.equal((await reply.json()).ok, true);
                    };
                    assert.equal((await backend.save()).mode, 'checkpoint');
                    world.hunger[1] = 68;
                    await send({type: 'player', x: 829.5, y: 900});
                    assert.equal((await backend.save()).mode, 'delta');
                    world.wallet.fill(77);
                    await send({type: 'delivery'});
                    assert.equal(world.treasury, 6075);
                    assert.equal((await backend.save()).mode, 'delta');
                    await send({type: 'speed', value: 1.5});
                    assert.equal((await backend.save()).mode, 'delta');
                    await writeFile('expected.json', JSON.stringify(world.serialize()));
                } finally {
                    await backend.close();
                }
            """],
            cwd=self.root, capture_output=True, timeout=15, check=True,
            env={key: value for key, value in os.environ.items()
                 if not key.upper().startswith("NODE_")},
        )
        self.base = self.root / "base.json"
        self.journal = self.root / "base.json.journal"
        self.lock = self.root / "base.json.lock"
        self.expected = self.root / "expected.json"

    def options(self, source, *mode):
        return (sys.executable, SCRIPT, source, "--engine", self.engine, *mode,
                "--known-layout", "v0.4.126-central", "--fresh-local-counters")

    def json_ok(self, *args):
        result = call(*args)
        self.assertEqual(result.returncode, 0, result.stderr)
        return json.loads(result.stdout)

    def test_real_archived_chain_restores_sparse_and_full_deltas_not_stale_base(self):
        files = (self.base, self.journal, self.lock)
        original = {file: (file.read_bytes(), file.stat().st_mtime_ns) for file in files}
        records = [json.loads(line) for line in original[self.journal][0].splitlines()]
        self.assertEqual([record["seq"] for record in records], [1, 2, 3])
        self.assertEqual(records[0]["delta"]["arrays"]["hunger"], {"changes": [1, 68]})
        self.assertEqual(records[1]["delta"]["arrays"]["wallet"], {"full": [77] * 6})
        self.assertEqual(json.loads(original[self.base][0])["treasury"], 6000)
        checked = self.json_ok(*self.options(self.base, "--check-regional-town"),
                               "--legacy-journal", self.journal)
        self.assertEqual(checked["status"], "compatible")
        self.assertEqual(checked["journal_records"], 3)
        seed, direct = (self.root / name for name in ("materialized", "direct"))
        denied = call(*self.options(self.base, "--seed-regional-town", seed))
        self.assertNotEqual(denied.returncode, 0)
        self.assertIn(b"legacy journal present", denied.stderr)
        self.assertFalse(seed.exists())
        self.json_ok(*self.options(self.base, "--seed-regional-town", seed),
                     "--legacy-journal", self.journal)
        self.json_ok(*self.options(self.expected, "--seed-regional-town", direct))
        self.assertEqual(seed.read_bytes(), direct.read_bytes())
        cli = (self.town, "--legacy-central", "6")
        resumed = self.json_ok(*cli, "status", seed)
        self.assertEqual(resumed["treasury"], 6075)
        self.assertEqual(resumed["wallets"], [77] * 6)
        self.assertEqual(resumed["hunger"][1], 68)
        self.assertEqual(resumed["playback_rate"], 1.5)
        self.assertEqual(self.json_ok(*cli, "advance", seed, 2),
                         self.json_ok(*cli, "advance", direct, 2))
        self.assertEqual(seed.read_bytes(), direct.read_bytes())
        for file in files:
            self.assertEqual((file.read_bytes(), file.stat().st_mtime_ns), original[file])

    def test_broken_chain_ambiguous_intent_and_valid_hash_bad_delta_never_write(self):
        raw = self.journal.read_bytes()
        first, second, third = raw.splitlines(keepends=True)
        invalid_sparse = json.loads(first)
        invalid_sparse["delta"] = {"fields": {}, "arrays": {"wallet": {"changes": [0, 5, 0, 6]}}}
        digest = json.dumps([1, invalid_sparse["prev"], invalid_sparse["delta"]],
                            separators=(",", ":"), ensure_ascii=False).encode("utf-8")
        invalid_sparse["hash"] = hashlib.sha256(digest).hexdigest()
        variants = [
            (raw[:-1], "incomplete"),
            (second + first + third, "sequence or predecessor"),
            (second + third, "sequence or predecessor"),
            (first + second.replace(b'"treasury":6075', b'"treasury":6076') + third, "digest mismatch"),
            (first.replace(b'"seq":1', b'"seq":1,"seq":1') + second + third, "duplicate JSON"),
            (json.dumps(invalid_sparse, separators=(",", ":")).encode() + b"\n", "sparse resident index"),
        ]
        for journal, reason in variants:
            with self.subTest(reason=reason):
                self.journal.write_bytes(journal)
                self.refused_pair(reason)
                self.assertEqual(self.journal.read_bytes(), journal)
        self.journal.write_bytes(raw)
        intent = self.root / "base.json.compact"
        intent.write_bytes(b'{"previous":"pending"}')
        self.refused_pair("compaction intent")
        self.assertEqual(intent.read_bytes(), b'{"previous":"pending"}')
        self.assertEqual(self.journal.read_bytes(), raw)

    def refused_pair(self, reason):
        output = self.root / "never-created"
        diagnostic = call(*self.options(self.base, "--check-regional-town"),
                          "--legacy-journal", self.journal)
        self.assertEqual(diagnostic.returncode, 2, diagnostic.stderr)
        result = json.loads(diagnostic.stdout)
        self.assertEqual(result["stage"], "journal_validation")
        self.assertIn(reason, result["reason"])
        failed = call(*self.options(self.base, "--seed-regional-town", output),
                      "--legacy-journal", self.journal)
        self.assertNotEqual(failed.returncode, 0)
        self.assertFalse(output.exists())

    def test_active_archived_lock_and_explicit_wrong_sibling_refused(self):
        try:
            import fcntl
        except ImportError:
            self.skipTest("portable frozen-lock checks require fcntl on the fixture host")
        with self.lock.open("rb") as held:
            fcntl.flock(held.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
            self.refused_pair("active writer")
        different = self.root / "elsewhere.journal"
        different.write_bytes(self.journal.read_bytes())
        result = call(*self.options(self.base, "--check-regional-town"),
                      "--legacy-journal", different)
        self.assertEqual(result.returncode, 2)
        self.assertIn("exact sibling", json.loads(result.stdout)["reason"])


if __name__ == "__main__":
    unittest.main()
