"""Portable refusal tests for verifying the old journal-cleared boundary."""
import json
import os
from pathlib import Path
import runpy
import tempfile
import unittest

PATH = Path(__file__).resolve().parents[1] / "legacy-cleared-clock.py"
POLICY = runpy.run_path(str(PATH))
sha = POLICY["sha"]


class ClearedCut(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.base = self.root / "world.json"
        self.intent = self.root / "world.json.compact"
        self.journal = self.root / "world.json.journal"
        self.lock = self.root / "world.json.lock"
        self.next = b'{"v":3}'
        self.marker = json.dumps({"previous": sha(b"prior"), "next": sha(self.next),
                                  "journal": sha(b"retained records\n")}).encode("ascii")
        self.base.write_bytes(self.next)
        self.intent.write_bytes(self.marker)
        self.journal.write_bytes(b"")
        self.lock.write_bytes(b"")

    def test_exact_cleared_cut_never_accepts_a_missing_or_nonempty_journal(self):
        def read():
            return POLICY["observe_cleared"](self.base, sha(self.next), sha(self.marker))
        if os.name == "nt":
            with self.assertRaises(ValueError):
                read()
            return
        self.assertEqual(read(), self.next)
        self.journal.unlink()
        with self.assertRaises(OSError):
            read()
        self.journal.write_bytes(b"changed")
        with self.assertRaises(ValueError):
            read()
        self.assertEqual(self.journal.read_bytes(), b"changed")
        self.journal.write_bytes(b"")
        self.intent.unlink()
        with self.assertRaises(OSError):
            read()
        self.assertEqual(self.base.read_bytes(), self.next)


@unittest.skipUnless(os.name != "nt" and __import__("shutil").which("node"),
                     "requires the original advisory lease and replay runtime")
class VerifiedCut(unittest.TestCase):
    def setUp(self):
        import test_legacy_clock_rotation as fixture
        self.support = fixture.RotationCut("test_explicit_successor_requires_the_real_retained_predecessor_and_published_base")
        self.support.setUp()
        self.addCleanup(self.support.doCleanups)
        intent, _, previous = self.support.successor()
        self.packet, self.pin = self.support.publish(
            "successor-with-predecessor", "--legacy-compaction-intent", intent,
            "--legacy-compaction-predecessor", previous)
        self.base, self.journal, self.pins = self.support.base, self.support.journal, self.support.pins
        self.root = self.support.root

    def invoke(self, *args, pin=None):
        import subprocess
        import sys
        return subprocess.run([sys.executable, PATH, self.base, "--preclear-handoff", self.packet,
                               "--preclear-handoff-sha256", self.pin if pin is None else pin,
                               "--capture-pins", self.pins, *args], capture_output=True,
                              check=False, timeout=30)

    def test_preclear_handoff_binds_the_same_successor_without_replaying_empty_journal(self):
        for result in (self.invoke(), self.invoke(pin="0"*64)):
            self.assertEqual((result.returncode,result.stdout),(2,b""))
        self.journal.write_bytes(b"")
        earlier = {p.name:p.read_bytes() for p in self.root.iterdir()}
        result = self.invoke()
        self.assertEqual(result.returncode,0,result.stderr)
        report = json.loads(result.stdout)
        self.assertEqual(report["world_tick"],7)
        self.assertTrue(report["cleared_journal_observed"])
        self.assertFalse(report["original_chain_replayed"])
        self.assertFalse(report["world_state_migrated"])
        self.assertEqual({p.name:p.read_bytes() for p in self.root.iterdir()},earlier)
        self.base.write_bytes(self.base.read_bytes()+b" ")
        refused = self.invoke()
        self.assertEqual((refused.returncode,refused.stdout),(2,b""))

    def test_receiving_check_requires_both_exact_clock_and_the_cleared_cut(self):
        received = self.root / "received-clock"
        expected = POLICY["ORIGIN"]["fresh_clock"]()
        received.write_bytes(expected)
        self.assertEqual(self.invoke("--verify-fresh-clock", received).returncode, 2)
        self.journal.write_bytes(b"")
        frozen = {p.name: p.read_bytes() for p in self.root.iterdir()}
        result = self.invoke("--verify-fresh-clock", received)
        self.assertEqual(result.returncode, 0, result.stderr)
        report = json.loads(result.stdout)
        self.assertIs(report["receiving_clock_checked"], True)
        self.assertEqual(report["native_checkpoint_sha256"], sha(expected))
        self.assertIs(report["new_fresh_clock_published"], False)
        self.assertIs(report["native_clock_started_or_advanced"], False)
        self.assertEqual({p.name: p.read_bytes() for p in self.root.iterdir()}, frozen)
        received.write_bytes(expected[:-1] + bytes([expected[-1] ^ 1]))
        result = self.invoke("--verify-fresh-clock", received)
        self.assertEqual((result.returncode, result.stdout), (2, b""))
        self.assertNotEqual(received.read_bytes(), expected)

    def test_plan_repeats_byte_for_byte_and_creates_nothing(self):
        self.assertEqual(self.invoke("--plan-fresh-clock").returncode, 2)
        self.journal.write_bytes(b"")
        frozen = {p.name: p.read_bytes() for p in self.root.iterdir()}
        first = self.invoke("--plan-fresh-clock")
        self.assertEqual(first.returncode, 0, first.stderr)
        self.assertEqual(first.stdout, self.invoke("--plan-fresh-clock").stdout)
        plan = json.loads(first.stdout)
        self.assertEqual(plan["schema"], "simumonde-cleared-fresh-clock-plan-v1")
        self.assertEqual(plan["successor_sha256"], sha(self.base.read_bytes()))
        self.assertEqual(plan["preclear_handoff_sha256"], self.pin)
        self.assertEqual(plan["native_checkpoint_sha256"], sha(POLICY["ORIGIN"]["fresh_clock"]()))
        self.assertEqual({p.name: p.read_bytes() for p in self.root.iterdir()}, frozen)

    def test_plan_pinned_publication_checks_receipt_before_touching_destination(self):
        target = self.root / "reviewed-fresh-clock"
        self.journal.write_bytes(b"")
        reviewed = self.invoke("--plan-fresh-clock")
        self.assertEqual(reviewed.returncode, 0, reviewed.stderr)
        args = "--materialize-fresh-clock", target, "--expect-plan-sha256"
        for pin in ("0" * 64, self.pin, "not-a-pin"):
            result = self.invoke(*args, pin)
            self.assertEqual((result.returncode, result.stdout), (2, b""))
            self.assertFalse(target.exists())
        self.assertEqual(self.invoke("--expect-plan-sha256", sha(reviewed.stdout)).returncode, 2)
        result = self.invoke(*args, sha(reviewed.stdout))
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(sha(target.read_bytes()), json.loads(reviewed.stdout)["native_checkpoint_sha256"])
        self.assertEqual(self.invoke(*args, sha(reviewed.stdout)).returncode, 2)
        self.assertEqual(self.invoke("--verify-fresh-clock", target).returncode, 0)

    def test_explicit_fresh_clock_materialization_never_overwrites_or_repairs(self):
        self.journal.write_bytes(b"")
        target = self.root / "new-neutral-clock"
        original = {p.name:p.read_bytes() for p in self.root.iterdir()}
        self.assertEqual(self.invoke("--materialize-fresh-clock", target, pin="1"*64).returncode,2)
        self.assertFalse(target.exists())
        self.assertEqual(self.invoke("--materialize-fresh-clock", self.base).returncode,2)
        forbidden = self.root / "unrelated.json.journal"
        self.assertEqual(self.invoke("--materialize-fresh-clock", forbidden).returncode,2)
        self.assertFalse(forbidden.exists())
        result = self.invoke("--materialize-fresh-clock", target)
        self.assertEqual(result.returncode,0,result.stderr)
        self.assertTrue(json.loads(result.stdout)["new_fresh_clock_published"])
        self.assertEqual(target.read_bytes(),POLICY["ORIGIN"]["fresh_clock"]())
        self.assertEqual(self.invoke("--materialize-fresh-clock", target).returncode,2)
        self.assertEqual({p.name:p.read_bytes() for p in self.root.iterdir() if p != target},original)
