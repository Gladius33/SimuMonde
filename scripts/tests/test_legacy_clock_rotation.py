"""Synthetic and independently pinned rotation cuts; no legacy files in Git."""
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
import unittest

import test_audit_legacy_journal as fixture

PATH = Path(__file__).resolve().parents[1] / "legacy-clock-rotation.py"


@unittest.skipUnless(shutil.which("node"), "Node.js is required for archived-format replay")
class RotationCut(unittest.TestCase):
    def setUp(self):
        support = fixture.PublicFrozenPairAudit("test_scoped_replay_audit_matches_expected_bytes_without_import_or_disclosure")
        support.setUp()
        self.addCleanup(support.doCleanups)
        self.root, self.base, self.journal = support.root, support.base, support.journal
        self.pins = self.root / "trusted-cut.json"
        previous = json.loads(self.base.read_bytes()) | {"speed":1,"paused":False}
        self.base.write_bytes(fixture.dump(previous | {"tickCount":7,"time":28800.23333333333}))
        self.journal.write_bytes(b"")
        self.pin_empty()

    def pin_empty(self):
        outcome = fixture.audit(self.base, self.journal, "--emit-audit-pins")
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        self.pins.write_bytes(fixture.dump(json.loads(outcome.stdout)["pins"]))

    def call(self, source, mode, *args):
        return subprocess.run([sys.executable, PATH, source, "--mode", mode, "--capture-pins", self.pins, *args],
                              capture_output=True, check=False, timeout=30)

    def publish(self, mode, *args):
        packet = self.root / "clock-rotation"
        result = self.call(self.base, mode, "--legacy-journal", self.journal, "--output-handoff", packet, *args)
        self.assertEqual(result.returncode, 0, result.stderr)
        digest = hashlib.sha256(packet.read_bytes()).hexdigest()
        self.assertEqual(json.loads(result.stdout)["handoff_sha256"], digest)
        return packet, digest

    def test_explicit_empty_pair_has_its_own_scope_and_needs_no_old_files_to_verify(self):
        originals = {p.name:p.read_bytes() for p in self.root.iterdir()}
        packet, digest = self.publish("empty-pair")
        self.assertTrue(packet.read_bytes().startswith(b"SMLOR003"))
        self.assertEqual(originals,{p.name:p.read_bytes() for p in self.root.iterdir() if p != packet})
        self.base.unlink()
        self.journal.unlink()
        checkpoint = self.root / "new-neutral-clock"
        answer = self.call(packet, "empty-pair", "--handoff-sha256", digest, "--materialize-clock", checkpoint)
        self.assertEqual(answer.returncode, 0, answer.stderr)
        state = json.loads(answer.stdout)
        self.assertEqual(state["rotation_cut"]["origin"]["world_tick"],7)
        self.assertEqual(state["rotation_cut"]["capture"]["records"],0)
        self.assertFalse(state["rotation_cut"]["legacy_store_repaired"])
        self.assertFalse(state["native_clock_started_or_advanced"])
        self.assertTrue(checkpoint.read_bytes().startswith(b"SMCMIT02"))
        checkpoint.write_bytes(b"untouched target")
        self.assertEqual(self.call(packet, "empty-pair", "--handoff-sha256", digest,
                                   "--materialize-clock", checkpoint).returncode,2)
        self.assertEqual(checkpoint.read_bytes(), b"untouched target")

    def test_empty_pair_refuses_retained_delta_or_pending_marker_even_if_base_matches(self):
        options = ("--legacy-journal", self.journal)
        raw = self.base.read_bytes()
        previous = hashlib.sha256(raw).hexdigest()
        delta = {"fields":{"tickCount":8},"arrays":{}}
        digest = hashlib.sha256(fixture.dump([1,previous,delta])).hexdigest()
        self.journal.write_bytes(fixture.dump({"seq":1,"prev":previous,"delta":delta,"hash":digest})+b"\n")
        self.pin_empty()
        result = self.call(self.base,"empty-pair",*options)
        self.assertEqual(result.returncode,2)
        self.assertEqual(result.stdout,b"")
        self.journal.write_bytes(b"")
        self.pin_empty()
        marker = self.base.with_suffix(self.base.suffix + ".compact")
        marker.write_bytes(b"explicitly pending")
        self.assertEqual(self.call(self.base,"empty-pair",*options).returncode,2)
        self.assertEqual(marker.read_bytes(),b"explicitly pending")
