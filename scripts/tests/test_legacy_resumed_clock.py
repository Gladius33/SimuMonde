"""Read-only, forward-only, exact chain evidence after old compaction finishes."""
import hashlib
import json
import os
import runpy
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

import test_audit_legacy_journal as audit
import test_legacy_clock_rotation as rotation

TOOL = Path(__file__).resolve().parents[1] / "legacy-resumed-clock.py"
ORIGIN = runpy.run_path(str(TOOL.with_name("legacy-clock-origin.py")))


def call(base, handoff, digest, before, after, *options):
    return subprocess.run([sys.executable, TOOL, base, "--preclear-handoff", handoff,
                           "--preclear-handoff-sha256", digest, "--before-pins", before,
                           "--after-pins", after, *options], capture_output=True, timeout=25)


class PortableRefusal(unittest.TestCase):
    def test_missing_evidence_has_no_stdout_and_leaves_destination_unchanged(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            base = root / "world"
            base.write_bytes(b"untouched")
            result = call(base, root / "missing", "0" * 64, root / "before", root / "after")
            self.assertEqual((result.returncode, result.stdout), (2, b""))
            self.assertEqual({p.name:p.read_bytes() for p in root.iterdir()}, {"world":b"untouched"})


@unittest.skipUnless(os.name != "nt" and shutil.which("node"), "requires original advisory lease and replay runtime")
class ResumedCut(unittest.TestCase):
    def setUp(self):
        support = rotation.RotationCut("test_explicit_successor_requires_the_real_retained_predecessor_and_published_base")
        support.setUp()
        self.addCleanup(support.doCleanups)
        intent, self.lock, retained = support.successor()
        self.handoff, self.digest = support.publish(
            "successor-with-predecessor", "--legacy-compaction-intent", intent,
            "--legacy-compaction-predecessor", retained)
        self.root, self.before, self.base, self.journal = support.root, support.pins, support.base, support.journal
        self.after = self.root / "resumed-trusted-pins"
        self.intent = intent
        self.old_journal = self.journal.read_bytes()
        intent.unlink()
        retained.unlink()
        self.set_after(8, 28800.26666666666)

    def set_after(self, tick, time):
        self.set_after_records([{"tickCount":tick, "time":time}])

    def set_after_records(self, changes):
        base_raw = self.base.read_bytes()
        sha = lambda data: hashlib.sha256(data).hexdigest()
        start = previous = sha(base_raw)
        state = json.loads(base_raw)
        rows = []
        for sequence, fields in enumerate(changes, start=1):
            delta = {"fields":fields,"arrays":{}}
            digest = sha(audit.dump([sequence,previous,delta]))
            rows.append(audit.dump({"seq":sequence,"prev":previous,"delta":delta,
                                   "hash":digest}) + b"\n")
            state.update(fields)
            previous = digest
        journal = b"".join(rows)
        self.journal.write_bytes(journal)
        self.after.write_bytes(audit.dump({"schema":"simumonde-legacy-journal-pins-v1",
                                           "evidence":"verified_frozen_pair","records":len(rows),
                                           "sha256":{"base":start,"journal":sha(journal),
                                                     "materialized":sha(audit.dump(state))}}))

    def result(self):
        return call(self.base, self.handoff, self.digest, self.before, self.after)

    def test_extension_of_exact_successor_is_reported_without_repair(self):
        before = {p.name:p.read_bytes() for p in self.root.iterdir()}
        result = self.result()
        self.assertEqual(result.returncode,0,result.stderr)
        payload = json.loads(result.stdout)
        self.assertEqual((payload["previous_world_tick"],payload["world_tick"],payload["resumed_records"]),(7,8,1))
        self.assertFalse(payload["world_state_migrated"])
        self.assertFalse(payload["native_clock_started_or_advanced"])
        self.assertEqual({p.name:p.read_bytes() for p in self.root.iterdir()},before)

    def test_resumed_clock_allows_stationary_receipt_boundaries_in_forward_chain(self):
        self.set_after_records([{}, {"tickCount":8, "time":28800.26666666666}, {}])
        result = self.result()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(json.loads(result.stdout)["resumed_records"], 3)

    def test_resumed_clock_refuses_intermediate_regressions_and_mode_excursions(self):
        final = {"tickCount":10, "time":28801, "speed":1, "paused":False}
        for fields in ({"tickCount":6}, {"time":28800}, {"paused":True}, {"speed":2}):
            with self.subTest(fields=fields):
                self.set_after_records([fields, final])
                before = {p.name:p.read_bytes() for p in self.root.iterdir()}
                result = self.result()
                self.assertEqual((result.returncode, result.stdout), (2, b""))
                self.assertEqual({p.name:p.read_bytes() for p in self.root.iterdir()}, before)

    def test_export_uses_exact_resumed_frontier_without_clobbering_files(self):
        target = self.root / "resumed-clock-origin.bin"
        refused = self.root / "other.lock"
        original = {p.name:p.read_bytes() for p in self.root.iterdir()}
        args = (self.base, self.handoff, self.digest, self.before, self.after)
        result = call(*args, "--export-clock-origin", target)
        self.assertEqual(result.returncode, 0, result.stderr)
        report = json.loads(result.stdout)
        data = target.read_bytes()
        digest = hashlib.sha256(data).hexdigest()
        self.assertEqual(report["exported_origin_sha256"], digest)
        origin, clock = ORIGIN["verify"](
            data, digest, report["resumed_materialized_sha256"])
        self.assertEqual(origin["world_tick"], 8)
        self.assertEqual(origin["world_time_seconds_f64_be"], report["world_time_seconds_f64_be"])
        self.assertEqual(clock, ORIGIN["fresh_clock"]())
        self.assertFalse(report["world_state_migrated"])
        for path in (target, refused, self.base, self.handoff):
            denied = call(*args, "--export-clock-origin", path)
            self.assertEqual((denied.returncode, denied.stdout), (2, b""))
        self.assertFalse(refused.exists())
        self.assertEqual({p.name:p.read_bytes() for p in self.root.iterdir()},
                         original | {target.name:data})

    def test_received_origin_checks_exact_history_not_just_tick_and_time(self):
        target = self.root / "received-origin.bin"
        args = (self.base, self.handoff, self.digest, self.before, self.after)
        result = call(*args, "--export-clock-origin", target)
        self.assertEqual(result.returncode, 0, result.stderr)
        original = target.read_bytes()
        verify = call(*args, "--verify-clock-origin", target)
        self.assertEqual(verify.returncode, 0, verify.stderr)
        self.assertEqual(json.loads(verify.stdout)["verified_origin_sha256"],
                         hashlib.sha256(original).hexdigest())
        self.set_after_records([{"tickCount":8, "time":28800.26666666666, "temperature":18}])
        alternate = self.root / "alternate-origin.bin"
        self.assertEqual(call(*args, "--export-clock-origin", alternate).returncode, 0)
        self.assertNotEqual(alternate.read_bytes(), original)
        denied = call(*args, "--verify-clock-origin", target)
        self.assertEqual((denied.returncode, denied.stdout), (2, b""))
        self.assertEqual(target.read_bytes(), original)
        prior = alternate.read_bytes()
        corrupt = prior[:-1] + bytes([prior[-1] ^ 1])
        alternate.write_bytes(corrupt)
        denied = call(*args, "--verify-clock-origin", alternate)
        self.assertEqual((denied.returncode, denied.stdout), (2, b""))
        self.assertEqual(alternate.read_bytes(), corrupt)

    def test_clock_transfer_distinguishes_chains_with_identical_materialized_world(self):
        args = (self.base, self.handoff, self.digest, self.before, self.after)
        first = self.root / "first-transfer"
        first_origin = self.root / "first-origin"
        self.assertEqual(call(*args, "--export-clock-transfer", first).returncode, 0)
        self.assertEqual(call(*args, "--export-clock-origin", first_origin).returncode, 0)
        self.set_after_records([{}, {"tickCount":8, "time":28800.26666666666}])
        second = self.root / "second-transfer"
        second_origin = self.root / "second-origin"
        self.assertEqual(call(*args, "--export-clock-transfer", second).returncode, 0)
        self.assertEqual(call(*args, "--export-clock-origin", second_origin).returncode, 0)
        self.assertEqual(first_origin.read_bytes(), second_origin.read_bytes())
        self.assertNotEqual(first.read_bytes(), second.read_bytes())
        a, b = map(lambda x: json.loads(x.read_bytes()), (first, second))
        self.assertNotEqual(a["frontier"]["resumed_journal_sha256"],
                            b["frontier"]["resumed_journal_sha256"])
        self.assertNotEqual(a["evidence"]["resumed_pins_sha256"],
                            b["evidence"]["resumed_pins_sha256"])
        self.assertEqual(a["clock_origin_hex"], b["clock_origin_hex"])
        denied = call(*args, "--export-clock-transfer", second)
        self.assertEqual((denied.returncode, denied.stdout), (2, b""))

    def test_received_transfer_rejects_replayed_different_chain_with_equal_frontier(self):
        args = (self.base, self.handoff, self.digest, self.before, self.after)
        target = self.root / "transfer"
        self.assertEqual(call(*args, "--export-clock-transfer", target).returncode, 0)
        data = target.read_bytes()
        verified = call(*args, "--verify-clock-transfer", target)
        self.assertEqual(verified.returncode, 0, verified.stderr)
        self.assertEqual(json.loads(verified.stdout)["verified_transfer_sha256"],
                         hashlib.sha256(data).hexdigest())
        self.set_after_records([{}, {"tickCount":8, "time":28800.26666666666}])
        denied = call(*args, "--verify-clock-transfer", target)
        self.assertEqual((denied.returncode, denied.stdout, target.read_bytes()), (2, b"", data))
        oversize = self.root / "oversize-transfer"
        oversize.write_bytes(b"X" * 16385)
        denied = call(*args, "--verify-clock-transfer", oversize)
        self.assertEqual((denied.returncode, denied.stdout, oversize.stat().st_size), (2, b"", 16385))

    def test_materializes_only_after_chain_verification_and_never_overwrites(self):
        args = (self.base, self.handoff, self.digest, self.before, self.after)
        transfer = self.root / "transfer"
        clock = self.root / "native"
        denied = call(*args, "--materialize-verified-clock", clock)
        self.assertEqual((denied.returncode, denied.stdout), (2, b""))
        self.assertEqual(call(*args, "--export-clock-transfer", transfer).returncode, 0)
        original = transfer.read_bytes()
        transfer.write_bytes(original + bytes([10]))
        verify = ("--verify-clock-transfer", transfer, "--materialize-verified-clock", clock)
        denied = call(*args, *verify)
        self.assertEqual((denied.returncode, denied.stdout), (2, b""))
        self.assertFalse(clock.exists())
        transfer.write_bytes(original)
        received = call(*args, *verify)
        self.assertEqual(received.returncode, 0, received.stderr)
        self.assertEqual(clock.read_bytes(), ORIGIN["fresh_clock"]())
        self.assertEqual(json.loads(received.stdout)["world_tick"], 8)
        denied = call(*args, *verify)
        self.assertEqual((denied.returncode, denied.stdout), (2, b""))
        self.assertEqual(clock.read_bytes(), ORIGIN["fresh_clock"]())
        self.assertEqual(transfer.read_bytes(), original)

    def test_refuses_pending_marker_recycled_chain_and_correctly_pinned_time_rewind(self):
        original = self.journal.read_bytes()
        self.intent.write_bytes(b"pending another rotation")
        a = self.result()
        self.intent.unlink()
        self.journal.write_bytes(self.old_journal)
        b = self.result()
        self.set_after(8,28800.0)
        c = self.result()
        self.journal.write_bytes(original)  # correct chain but now against the wrong independent pin
        d = self.result()
        for denied in (a,b,c,d):
            self.assertEqual((denied.returncode,denied.stdout),(2,b""))


if __name__ == "__main__":
    unittest.main()
