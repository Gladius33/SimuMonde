"""Frozen lineage and output tests with generated content only."""
import hashlib
import json
import os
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



    def make_handoff(self):
        package = self.root / "sealed pair origin"
        args = ("--legacy-journal", self.journal, "--output-handoff", package)
        created = lineage(self.base, self.pins, *args)
        self.assertEqual(created.returncode, 0, created.stderr)
        original = package.read_bytes()
        self.assertTrue(original.startswith(b"SMLOR002"))
        self.assertEqual(json.loads(created.stdout)["handoff_sha256"], hashlib.sha256(original).hexdigest())
        self.assertEqual(lineage(self.base, self.pins, *args).returncode, 2)
        self.assertEqual(package.read_bytes(), original)
        return package, original

    def test_paired_lineage_materializes_after_legacy_source_is_gone_without_clobber(self):
        package, original = self.make_handoff()
        self.base.unlink()
        self.journal.unlink()
        checkpoint = self.root / "native"
        options = ("--handoff-sha256", hashlib.sha256(original).hexdigest(), "--materialize-clock", checkpoint)
        verified = lineage(package, self.pins, *options)
        self.assertEqual(verified.returncode, 0, verified.stderr)
        report = json.loads(verified.stdout)
        self.assertEqual(report["native_checkpoint_sha256"], hashlib.sha256(checkpoint.read_bytes()).hexdigest())
        self.assertTrue(report["new_clock_published"])
        self.assertFalse(report["native_clock_started_or_advanced"])
        self.assertTrue(checkpoint.read_bytes().startswith(b"SMCMIT02"))
        checkpoint.write_bytes(b"do not replace")
        self.assertEqual(lineage(package, self.pins, *options).returncode, 2)
        self.assertEqual(checkpoint.read_bytes(), b"do not replace")

    def test_paired_lineage_refuses_invalid_scopes_and_mismatched_independent_pins(self):
        package, original = self.make_handoff()
        checkpoint = self.root / "native"
        pins = self.pins.read_bytes()
        different = json.loads(pins)
        different["sha256"]["base"] = "e" * 64
        self.pins.write_bytes(dump(different))
        args = ("--materialize-clock", checkpoint)
        wrong = lineage(package, self.pins, "--handoff-sha256", hashlib.sha256(original).hexdigest(), *args)
        self.assertEqual(wrong.returncode, 2)
        self.assertEqual(wrong.stdout, b"")
        self.assertFalse(checkpoint.exists())
        self.pins.write_bytes(pins)
        # Recomputing both envelope hashes still must not make unrelated scope
        # or non-fresh checkpoint bytes acceptable.
        split = 16 + struct.unpack_from("<I", original, 8)[0]
        for body in (original[:-32].replace(b"world_state_migrated\":false", b"world_state_migrated\":true "),
                     original[:-33] + bytes([original[-33] ^ 1]),
                     original[:split].replace(b"verified_frozen_pair", b"untrusted_fake_mode_") + original[split:-32]):
            self.assertNotEqual(body, original[:-32])
            raw = body + hashlib.sha256(body).digest()
            package.write_bytes(raw)
            refused = lineage(package, self.pins, "--handoff-sha256", hashlib.sha256(raw).hexdigest(), *args)
            self.assertEqual(refused.returncode, 2, refused.stderr)
            self.assertEqual(refused.stdout, b"")
            self.assertFalse(checkpoint.exists())

    def test_paired_lineage_rechecks_exact_receiving_copy_without_changing_it(self):
        package, original = self.make_handoff()
        checkpoint = self.root / "received checkpoint"
        pin = "--handoff-sha256", hashlib.sha256(original).hexdigest()
        created = lineage(package, self.pins, *pin, "--materialize-clock", checkpoint)
        self.assertEqual(created.returncode, 0, created.stderr)
        verify = "--verify-clock", checkpoint
        before = checkpoint.read_bytes(), checkpoint.stat().st_mtime_ns
        checked = lineage(package, self.pins, *pin, *verify)
        self.assertEqual(checked.returncode, 0, checked.stderr)
        report = json.loads(checked.stdout)
        self.assertTrue(report["receiving_clock_checked"])
        self.assertFalse(report["new_clock_published"])
        self.assertFalse(report["native_clock_started_or_advanced"])
        self.assertEqual((checkpoint.read_bytes(), checkpoint.stat().st_mtime_ns), before)
        for different in [b"", before[0][:-1], before[0] + b"\x00", before[0][::-1]]:
            checkpoint.write_bytes(different)
            response = lineage(package, self.pins, *pin, *verify)
            self.assertEqual(response.returncode, 2, response.stderr)
            self.assertEqual(response.stdout, b"")
            self.assertEqual(checkpoint.read_bytes(), different)

    @unittest.skipUnless(os.environ.get("SIMUMONDE_LINEAGE_CLOCK_BIN"), "native clock binary not configured")
    def test_received_lineage_starts_the_same_fresh_native_clock_after_process_restart(self):
        binary = Path(os.environ["SIMUMONDE_LINEAGE_CLOCK_BIN"]).resolve()
        package, original = self.make_handoff()
        checkpoint, reference = self.root / "native", self.root / "native reference"
        pin = "--handoff-sha256", hashlib.sha256(original).hexdigest()
        created = lineage(package, self.pins, *pin, "--materialize-clock", checkpoint)
        self.assertEqual(created.returncode, 0, created.stderr)

        def clock(*args):
            result = subprocess.run([binary, *args], cwd=self.root, capture_output=True,
                                    check=False, timeout=30)
            self.assertEqual(result.returncode, 0, result.stderr)
            return json.loads(result.stdout)

        fresh = clock("init", reference)
        self.assertEqual(checkpoint.read_bytes(), reference.read_bytes())
        self.assertEqual(clock("status", checkpoint), fresh)
        self.assertEqual(fresh["counters"]["ticks"], 0)
        self.assertNotEqual(json.loads(lineage(package, self.pins, *pin).stdout)
                            ["lineage"]["origin"]["world_tick"], 0)
        receipt_key = "fresh_lineage_receipt_01"
        self.assertEqual(clock("advance", checkpoint, receipt_key, "100"),
                         clock("advance", reference, receipt_key, "100"))
        self.assertEqual(checkpoint.read_bytes(), reference.read_bytes())
        self.assertEqual(clock("status", checkpoint)["counters"]["ticks"], 1)
        committed = checkpoint.read_bytes()
        clock("advance", checkpoint, receipt_key, "100")
        self.assertEqual(checkpoint.read_bytes(), committed)
        self.assertEqual(clock("status", checkpoint)["counters"]["ticks"], 1)
        after_use = lineage(package, self.pins, *pin, "--verify-clock", checkpoint)
        self.assertEqual(after_use.returncode, 2, after_use.stderr)
        self.assertEqual(after_use.stdout, b"")
