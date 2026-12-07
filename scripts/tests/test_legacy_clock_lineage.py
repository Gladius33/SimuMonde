"""Frozen lineage and output tests with generated content only."""
import hashlib
import json
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import unittest

import test_audit_legacy_journal as frozen_pair
from test_audit_legacy_journal import audit, dump

SCRIPT = Path(__file__).resolve().parents[1] / "legacy-clock-lineage.py"


def lineage(source, pins, *args):
    return subprocess.run(
        [sys.executable, SCRIPT, source, "--capture-pins", pins, *args],
        capture_output=True, check=False, timeout=30,
    )


@unittest.skipUnless(shutil.which("node"), "Node.js is required for retained journal replay")
class FrozenClockLineage(unittest.TestCase):
    def setUp(self):
        # Reuse the generated World layout without importing other test cases.
        scratch = frozen_pair.PublicFrozenPairAudit("test_scoped_replay_audit_matches_expected_bytes_without_import_or_disclosure")
        scratch.setUp()
        self.addCleanup(scratch.doCleanups)
        self.root, self.base, self.journal = scratch.root, scratch.base, scratch.journal
        self.pins = self.root / "private lineage pins"
        base = json.loads(self.base.read_bytes()) | {"speed": 1, "paused": False}
        self.base.write_bytes(dump(base))
        self.base_state = base
        self.cut = {"time": 28800.033333333332, "tickCount": 1}
        self.write_pair(self.cut)
        self.write_pins()

    def write_pair(self, fields):
        previous = hashlib.sha256(self.base.read_bytes()).hexdigest()
        delta = {"fields": fields, "arrays": {}}
        record = {"seq": 1, "prev": previous, "delta": delta,
                  "hash": hashlib.sha256(dump([1, previous, delta])).hexdigest()}
        self.journal.write_bytes(dump(record) + b"\n")

    def write_pins(self):
        result = audit(self.base, self.journal, "--emit-audit-pins")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.pins.write_bytes(dump(json.loads(result.stdout)["pins"]))

    def test_paired_world_origin_binds_base_journal_and_materialized_cut(self):
        r = lineage(self.base, self.pins, "--legacy-journal", self.journal)
        self.assertEqual(r.returncode, 0, r.stderr)
        result = json.loads(r.stdout)
        self.assertEqual(result["frozen_pair"], json.loads(self.pins.read_bytes()))
        self.assertEqual(result["frozen_pair"]["records"], 1)
        self.assertEqual(result["origin"]["world_tick"], self.cut["tickCount"])
        self.assertEqual(result["origin"]["world_time_seconds_f64_be"], struct.pack(">d", self.cut["time"]).hex())
        self.assertEqual(result["origin"]["archive_source_sha256"],
                         result["frozen_pair"]["sha256"]["materialized"])
        self.assertNotEqual(result["origin"]["archive_source_sha256"],
                            result["frozen_pair"]["sha256"]["base"])
        self.assertFalse(result["origin"]["world_state_migrated"])

    def test_paired_world_origin_refuses_byte_drift_receipts_and_explicit_pause(self):
        option = ("--legacy-journal", self.journal)
        self.journal.write_bytes(b" " + self.journal.read_bytes())  # legal JSON, wrong capture
        self.assertEqual(lineage(self.base, self.pins, *option).stdout, b"")
        for extra in ({"paused": True}, {"speed": 2}, {"commandReceipts": [
                ["abcdefgh12345678", "a" * 64, {"ok": True}]]}):
            with self.subTest(extra=extra):
                self.write_pair(self.cut | extra)
                self.write_pins()
                r = lineage(self.base, self.pins, *option)
                self.assertEqual(r.returncode, 2)
                self.assertEqual(r.stdout, b"")
                self.assertNotIn(str(self.pins).encode(), r.stderr)

    def test_paired_world_origin_refuses_unrelated_empty_or_compacting_journal(self):
        unrelated = self.root / "unrelated.journal"
        unrelated.write_bytes(self.journal.read_bytes())
        options = ("--legacy-journal", self.journal)
        for option in ((), ("--legacy-journal", unrelated)):
            self.assertEqual(lineage(self.base, self.pins, *option).returncode, 2)
        marker = self.base.with_name(self.base.name + ".compact")
        marker.write_bytes(b"pending")
        self.assertEqual(lineage(self.base, self.pins, *options).returncode, 2)
        marker.unlink()
        self.journal.write_bytes(b"")
        self.write_pins()
        self.assertEqual(lineage(self.base, self.pins, *options).returncode, 2)


