"""A native diagnostic consumes only the verified frozen capture the operator pinned."""

import hashlib
import json
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import sys
import tempfile
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]
SCRIPT = SCRIPTS / "import-legacy-economy.py"
NODE = shutil.which("node")


def call(*arguments, cwd=None):
    return subprocess.run(arguments, cwd=cwd, capture_output=True, check=False, timeout=30)


def artifact(path):
    return path.read_bytes(), path.stat().st_mtime_ns


def dump(value):
    return json.dumps(value, separators=(",", ":"), sort_keys=True).encode("ascii")


@unittest.skipUnless(NODE, "Node.js is required for public historical replay")
class PublicPinnedPreflight(unittest.TestCase):
    def test_public_frozen_capture_rejects_bad_pins_before_engine(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            base = root / "frozen.json"
            journal = root / "frozen.json.journal"
            pins = root / "untrusted.json"
            columns = ("activity agentIds employer energy energyAcc goalX goalY health homeX homeY "
                       "hunger hungerAcc jobs lastUpdate nextDecision routeCount routeCursor routeNodes "
                       "social socialAcc state wallet workSeconds x y").split()
            raw = dump({"v": 3, "capacity": 1, "arrays": {
                key: [0] * (12 if key == "routeNodes" else 1) for key in columns
            }})
            base.write_bytes(raw)
            journal.write_bytes(b"")
            pins.write_bytes(b"{}")
            outcome = call(sys.executable, SCRIPT, base, "--check-regional-town", "--known-layout",
                           "v0.4.126-central", "--fresh-local-counters", "--engine", root / "never-run",
                           "--legacy-journal", journal, "--require-capture-pins", pins)
            self.assertEqual(outcome.returncode, 2)
            result = json.loads(outcome.stdout)
            self.assertEqual((result["status"], result["stage"]), ("incompatible", "capture_pins"))
            self.assertEqual(base.read_bytes(), raw)
            self.assertEqual(journal.read_bytes(), b"")
            self.assertNotIn(base.name.encode(), outcome.stdout)


@unittest.skipUnless(
    NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP") and os.environ.get("SIMUMONDE_LEGACY_IMPORT_BIN"),
    "private pinned reference and native importer binary required",
)
class PinnedNativePreflight(unittest.TestCase):
    def setUp(self):
        self.temp = Path(self.enterContext(tempfile.TemporaryDirectory()))
        support = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))
        reference = support["extract_reference"](Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), self.temp)
        self.base = self.temp / "private-frozen-base.json"
        self.journal = self.base.with_suffix(".json.journal")
        self.expected = self.temp / "expected.json"
        self.pins_path = self.temp / "private-trusted-pins.json"
        self.engine = Path(os.environ["SIMUMONDE_LEGACY_IMPORT_BIN"]).resolve()
        producer = call(
            NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World} from './src/core.mjs';
                import {openPersistence} from './outils/persistence.mjs';
                const world = new World(6, 7341);
                const owner = await openPersistence(process.argv[1]);
                assert.equal((await owner.save(world.serialize())).mode, 'checkpoint');
                world.hunger[1] = 68;
                const current = world.serialize();
                assert.equal((await owner.save(current)).mode, 'delta');
                await writeFile(process.argv[2], JSON.stringify(current));
            """, self.base, self.expected, cwd=reference,
        )
        self.assertEqual(producer.returncode, 0, producer.stderr)
        audit = call(sys.executable, SCRIPT, self.base, "--audit-legacy-journal",
                     "--legacy-journal", self.journal, "--emit-audit-pins")
        self.assertEqual(audit.returncode, 0, audit.stderr)
        self.pins = json.loads(audit.stdout)["pins"]
        self.assertEqual(self.pins, {
            "schema": "simumonde-legacy-journal-pins-v1", "evidence": "verified_frozen_pair",
            "records": 1, "sha256": {label: hashlib.sha256(path.read_bytes()).hexdigest()
                                      for label, path in (("base", self.base), ("journal", self.journal),
                                                          ("materialized", self.expected))},
        })
        self.pins_path.write_bytes(dump(self.pins))

    def preflight(self, pins_path, engine):
        return call(sys.executable, SCRIPT, self.base,
                    "--check-regional-town", "--known-layout", "v0.4.126-central",
                    "--fresh-local-counters", "--engine", engine,
                    "--legacy-journal", self.journal, "--require-capture-pins", pins_path)

    def verify_refused(self, result):
        self.assertEqual(result.returncode, 2, result.stderr)
        self.assertEqual(result.stderr, b"")
        report = json.loads(result.stdout)
        self.assertEqual(report["schema"], "simumonde-legacy-compat-v1")
        self.assertEqual(report["status"], "incompatible")
        self.assertEqual(report["stage"], "capture_pins")
        for value in (self.base.name, self.journal.name, self.pins_path.name, *self.pins["sha256"].values()):
            self.assertNotIn(value.encode(), result.stdout)
        self.assertNotIn("pins", report)

    def test_exact_capture_reaches_native_validator_and_never_touches_inputs(self):
        inputs = (self.base, self.journal, self.expected, self.pins_path)
        before = {path: artifact(path) for path in inputs}
        result = self.preflight(self.pins_path, self.engine)
        self.assertEqual(result.returncode, 0, result.stderr or result.stdout)
        report = json.loads(result.stdout)
        self.assertEqual(report["schema"], "simumonde-legacy-compat-v1")
        self.assertEqual(report["status"], "compatible")
        self.assertEqual(report["scope"], "v0.4.126-central-joined")
        self.assertEqual(report["journal_records"], 1)
        self.assertNotIn("pins", report)
        self.assertEqual({path: artifact(path) for path in inputs}, before)

    def test_missing_forged_and_changed_exact_bytes_never_reach_engine(self):
        absent_engine = self.temp / "engine-must-not-be-invoked"
        missing = self.temp / "missing-private-pin.json"
        self.verify_refused(self.preflight(missing, absent_engine))
        self.assertFalse(missing.exists())

        before = artifact(self.pins_path)
        forged = self.temp / "forged-pin.json"
        forged.write_bytes(dump(self.pins | {"sha256": self.pins["sha256"] | {"base": "0"*64}}))
        self.verify_refused(self.preflight(forged, absent_engine))
        malformed = self.temp / "malformed-pin.json"
        malformed.write_bytes(dump(self.pins | {"records": True}))
        self.verify_refused(self.preflight(malformed, absent_engine))

        original_base = artifact(self.base)
        # Leading space does not change the decoded or materialized state,
        # but it changes the exact independently pinned capture bytes.
        self.journal.write_bytes(b" " + self.journal.read_bytes())
        changed_journal = artifact(self.journal)
        audit = call(sys.executable, SCRIPT, self.base, "--audit-legacy-journal",
                     "--legacy-journal", self.journal, "--expect-materialized", self.expected)
        self.assertEqual(audit.returncode, 0, audit.stderr or audit.stdout)
        self.verify_refused(self.preflight(self.pins_path, absent_engine))
        self.assertEqual(artifact(self.base), original_base)
        self.assertEqual(artifact(self.journal), changed_journal)
        self.assertEqual(artifact(self.pins_path), before)
