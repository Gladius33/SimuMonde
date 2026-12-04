"""Read-only verification of the known frozen-pair wire, not native import."""

import hashlib
import io
import json
import os
from pathlib import Path
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import unittest
import zipfile


HERE = Path(__file__).resolve().parents[1]
SCRIPT = HERE / "import-legacy-economy.py"
CLOCK = HERE / "inspect-legacy-world-clock.py"
PIN = "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab"
NODE = shutil.which("node")
COLUMNS = """activity agentIds employer energy energyAcc goalX goalY health homeX homeY hunger
hungerAcc jobs lastUpdate nextDecision routeCount routeCursor routeNodes social socialAcc state
wallet workSeconds x y""".split()


def dump(value):
    return json.dumps(value, separators=(",", ":"), ensure_ascii=True).encode("ascii")


def audit(base, journal, *args):
    return subprocess.run(
        [sys.executable, SCRIPT, base, "--audit-legacy-journal", "--legacy-journal", journal, *args],
        capture_output=True, check=False, timeout=30,
    )


def clock(base, *args):
    return subprocess.run([sys.executable, CLOCK, base, *args], capture_output=True,
                          check=False, timeout=30)


@unittest.skipUnless(NODE, "Node.js is required to exercise the existing bounded decoder")
class PublicFrozenPairAudit(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.base = self.root / "private-readable-base.json"
        self.journal = self.root / (self.base.name + ".journal")
        self.expected = self.root / "expected.json"
        initial = {
            "v": 3, "capacity": 1, "time": 28800, "tickCount": 0, "playerX": 12,
            "playerY": 34, "treasury": 56, "food": 17, "medicine": 21,
            "production": 0, "treated": 0, "farmYield": 0,
            "arrays": {name: [0] * (12 if name == "routeNodes" else 1) for name in COLUMNS},
        }
        delta = {"fields": {"tickCount": 1, "time": 28801}, "arrays": {}}
        previous = hashlib.sha256(dump(initial)).hexdigest()
        record = {"seq": 1, "prev": previous, "delta": delta,
                  "hash": hashlib.sha256(dump([1, previous, delta])).hexdigest()}
        self.base.write_bytes(dump(initial))
        self.journal.write_bytes(dump(record) + b"\n")
        self.expected.write_bytes(dump(initial | delta["fields"]))

    def test_scoped_replay_audit_matches_expected_bytes_without_import_or_disclosure(self):
        before = {p.name: (p.read_bytes(), p.stat().st_mtime_ns) for p in self.root.iterdir()}
        outcome = audit(self.base, self.journal, "--expect-materialized", self.expected)
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        self.assertEqual(outcome.stderr, b"")
        self.assertEqual(json.loads(outcome.stdout), {
            "schema": "simumonde-legacy-journal-audit-v1", "scope": "v0.4.126-frozen-journal",
            "status": "verified", "native_compatibility": "not-assessed", "publishes_state": False,
            "evidence": "verified_frozen_pair", "records": 1,
            "retained_receipt_count": 0, "expected_bytes_matched": True,
        })
        self.assertEqual({p.name: (p.read_bytes(),p.stat().st_mtime_ns) for p in self.root.iterdir()}, before)

    def test_opt_in_pins_are_of_verified_buffers_and_not_emitted_on_refusal(self):
        normal = audit(self.base, self.journal)
        self.assertEqual(normal.returncode, 0)
        self.assertNotIn("pins", json.loads(normal.stdout))
        outcome = audit(self.base, self.journal, "--emit-audit-pins")
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        self.assertEqual(json.loads(outcome.stdout)["pins"], {
            "schema": "simumonde-legacy-journal-pins-v1",
            "evidence": "verified_frozen_pair", "records": 1,
            "sha256": {name: hashlib.sha256(path.read_bytes()).hexdigest() for name, path in (
                ("base", self.base), ("journal", self.journal), ("materialized", self.expected),
            )},
        })
        self.assertNotIn(self.base.name.encode(), outcome.stdout)
        self.expected.write_bytes(b"does not match")
        refused = audit(self.base, self.journal, "--emit-audit-pins", "--expect-materialized", self.expected)
        self.assertEqual(refused.returncode, 2)
        self.assertNotIn("pins", json.loads(refused.stdout))

    def test_trusted_pins_bind_frozen_sources_not_just_the_materialized_json(self):
        pin_path = self.root / "private-pins.json"
        observed = audit(self.base, self.journal, "--emit-audit-pins")
        self.assertEqual(observed.returncode, 0)
        pins = json.loads(observed.stdout)["pins"]
        pin_path.write_bytes(dump(pins))
        result = audit(self.base, self.journal, "--expect-audit-pins", pin_path)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertTrue(json.loads(result.stdout)["expected_pins_matched"])
        self.assertNotIn("pins", json.loads(result.stdout))

        # Legal whitespace changes the captured journal bytes, not its
        # replayed state. An independently supplied exact capture pin must fail.
        before = self.journal.read_bytes()
        modified = b" " + before
        self.journal.write_bytes(modified)
        self.assertEqual(audit(self.base,self.journal,"--expect-materialized",self.expected).returncode,0)
        refused = audit(self.base, self.journal, "--expect-audit-pins", pin_path)
        self.assertEqual(refused.returncode, 2, refused.stderr)
        self.assertEqual(json.loads(refused.stdout)["reason"], "expected_pins")
        self.assertNotIn(self.journal.name.encode(), refused.stdout)
        self.assertNotIn(pins["sha256"]["journal"].encode(), refused.stdout)
        self.assertEqual(self.journal.read_bytes(), modified)
        self.assertEqual(pin_path.read_bytes(), dump(pins))

        pin_path.write_bytes(b" " * 4097)
        oversized = audit(self.base, self.journal, "--expect-audit-pins", pin_path)
        self.assertEqual(oversized.returncode, 2)
        self.assertEqual(json.loads(oversized.stdout)["reason"], "expected_pins")

    def test_pinned_pair_projects_only_replayed_clock_without_touching_inputs(self):
        pin_path = self.root / "private-clock-pins.json"
        observed = audit(self.base, self.journal, "--emit-audit-pins")
        self.assertEqual(observed.returncode, 0, observed.stderr)
        pins = json.loads(observed.stdout)["pins"]
        pin_path.write_bytes(dump(pins))
        opts = ("--legacy-journal", self.journal, "--require-capture-pins", pin_path)
        before = {p.name: (p.read_bytes(), p.stat().st_mtime_ns) for p in self.root.iterdir()}
        outcome = clock(self.base, *opts)
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        self.assertEqual(outcome.stderr, b"")
        self.assertEqual(outcome.stdout, clock(self.expected).stdout)
        self.assertEqual(json.loads(outcome.stdout), {
            "schema": "simumonde-legacy-world-clock-v1", "scope": "metadata-only",
            "version": 3, "tickCount": 1, "time": 28801, "speed": 1,
            "paused": False, "defaulted": ["speed", "paused"],
        })
        self.assertEqual({p.name: (p.read_bytes(), p.stat().st_mtime_ns) for p in self.root.iterdir()}, before)
        for arguments in ((), opts[:2], opts[2:]):
            attempt = clock(self.base, *arguments)
            self.assertEqual(attempt.returncode, 2, attempt.stderr)
            self.assertEqual(attempt.stdout, b"")

        # The reconstructed clock still matches, but the inspected bytes were not approved.
        modified = b" " + self.journal.read_bytes()
        self.journal.write_bytes(modified)
        self.assertEqual(audit(self.base, self.journal, "--expect-materialized", self.expected).returncode, 0)
        refusal = clock(self.base, *opts)
        self.assertEqual(refusal.returncode, 2, refusal.stderr)
        self.assertEqual(refusal.stdout, b"")
        for secret in (pin_path.name, self.journal.name, pins["sha256"]["journal"]):
            self.assertNotIn(secret.encode(), refusal.stderr)
        self.assertEqual(self.journal.read_bytes(), modified)
        self.assertEqual(pin_path.read_bytes(), dump(pins))

    def test_bad_chain_or_materialized_mismatch_never_reports_a_verified_result(self):
        original = self.journal.read_bytes()
        self.expected.write_bytes(self.expected.read_bytes() + b"\n")
        result = audit(self.base, self.journal, "--expect-materialized", self.expected)
        self.assertEqual(result.returncode, 2)
        self.assertEqual(json.loads(result.stdout)["reason"], "expected_bytes")
        self.assertNotIn(b"records", result.stdout)
        self.assertNotIn(self.expected.name.encode(), result.stdout)
        self.journal.write_bytes(original.replace(b'"seq":1', b'"seq":2'))
        result = audit(self.base, self.journal)
        self.assertEqual(result.returncode, 2)
        self.assertEqual(json.loads(result.stdout)["reason"], "capture_and_replay")
        self.assertNotIn(b"records", result.stdout)
        self.assertNotIn(self.base.name.encode(), result.stdout)
        result = audit(self.base, self.journal, "--engine", self.root / "never-run")
        self.assertEqual(result.returncode, 2)
        self.assertEqual(result.stdout, b"")
        self.assertFalse((self.root / "never-run").exists())


@unittest.skipUnless(NODE and os.name == "posix" and os.environ.get("SIMUMONDE_REFERENCE_ZIP"),
                     "private pinned archived writer and POSIX process semantics are required")
class ArchivedCrashFrozenPairAudit(unittest.TestCase):
    def test_actual_archived_journal_synced_cut_can_be_verified_read_only(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            with Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]).open("rb") as file:
                source = file.read(2 * 1024 * 1024 + 1)
            self.assertLessEqual(len(source), 2 * 1024 * 1024)
            self.assertEqual(hashlib.sha256(source).hexdigest(), PIN)
            with zipfile.ZipFile(io.BytesIO(source)) as archive:
                for path in archive.namelist():
                    match = re.fullmatch(r"SimuMonde-v0\.4\.126/((?:src|outils)/[a-z][a-z0-9-]*\.mjs)", path)
                    if match:
                        target = root / match[1]
                        target.parent.mkdir(exist_ok=True)
                        target.write_bytes(archive.read(path))
            env = {k: v for k, v in os.environ.items() if not k.upper().startswith("NODE_")}
            init = subprocess.run([NODE, "--input-type=module", "-e", """
                import {writeFile} from 'node:fs/promises';
                import {World} from './src/core.mjs';
                import {openPersistence} from './outils/persistence.mjs';
                const world = new World(4,17);
                const owner = await openPersistence('base.json');
                await owner.save(world.serialize());
                world.step();
                world.speed = 2;
                await writeFile('expected.json', JSON.stringify(world.serialize()));
            """], env=env, cwd=root, capture_output=True, check=False, timeout=15)
            self.assertEqual(init.returncode, 0, init.stderr)
            crash = subprocess.run([NODE, "--input-type=module", "-e", """
                import {readFile} from 'node:fs/promises';
                import {openPersistence} from './outils/persistence.mjs';
                const owner = await openPersistence('base.json', {compactAfter:1,
                  onPhase: phase => {if (phase === 'journal-synced') process.kill(process.pid,'SIGKILL');}});
                await owner.save(JSON.parse(await readFile('expected.json','utf8')));
            """], env=env, cwd=root, capture_output=True, check=False, timeout=15)
            self.assertEqual(crash.returncode, -signal.SIGKILL, crash.stderr)
            base, journal, expected = [root / name for name in ("base.json","base.json.journal","expected.json")]
            self.assertFalse((root / "base.json.compact").exists())
            originals = [p.read_bytes() for p in (base, journal, expected)]
            result = audit(base, journal, "--expect-materialized", expected)
            self.assertEqual(result.returncode, 0, result.stderr)
            report = json.loads(result.stdout)
            self.assertEqual((report["status"],report["records"],report["expected_bytes_matched"]),
                             ("verified",1,True))
            emission = audit(base, journal, "--emit-audit-pins")
            self.assertEqual(emission.returncode, 0, emission.stderr)
            pins = root / "trusted-pins.json"
            pins.write_bytes(dump(json.loads(emission.stdout)["pins"]))
            inspected = clock(base, "--legacy-journal", journal, "--require-capture-pins", pins)
            self.assertEqual(inspected.returncode, 0, inspected.stderr)
            self.assertEqual(inspected.stdout, clock(expected).stdout)
            result_clock = json.loads(inspected.stdout)
            self.assertEqual(result_clock["speed"], 2)
            self.assertEqual(result_clock["tickCount"], json.loads(originals[-1])["tickCount"])
            self.assertEqual([p.read_bytes() for p in (base,journal,expected)], originals)
            self.assertFalse((root / "base.json.compact").exists())
