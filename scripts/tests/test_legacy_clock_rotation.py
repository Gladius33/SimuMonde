"""Synthetic and independently pinned rotation cuts; no legacy files in Git."""
import hashlib
import json
import os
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
        absent_marker = self.base.with_suffix(self.base.suffix + ".compact")
        rejected = self.call(self.base, "empty-pair", "--legacy-journal", self.journal,
                             "--output-handoff", absent_marker)
        self.assertEqual(rejected.returncode, 2)
        self.assertEqual(rejected.stdout, b"")
        self.assertFalse(absent_marker.exists())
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

    def pending(self):
        digest = lambda raw: hashlib.sha256(raw).hexdigest()
        base = json.loads(self.base.read_bytes())
        transition = {"tickCount":7,"time":28800.23333333333}
        prior = fixture.dump(base | {"tickCount":0,"time":28800})
        self.base.write_bytes(prior)
        later = fixture.dump(json.loads(prior) | transition)
        change = {"fields":transition,"arrays":{}}
        previous = digest(prior)
        raw = fixture.dump({"seq":1,"prev":previous,"delta":change,
                            "hash":digest(fixture.dump([1,previous,change]))})+b"\n"
        self.journal.write_bytes(raw)
        intent = self.base.with_suffix(self.base.suffix + ".compact")
        ref = fixture.dump({"previous":previous,"next":digest(later),"journal":digest(raw)})
        intent.write_bytes(ref)
        lock = self.base.with_suffix(self.base.suffix + ".lock")
        lock.write_bytes(b"")
        self.pins.write_bytes(fixture.dump({"schema":"simumonde-legacy-journal-pins-v1",
                            "evidence":"verified_predecessor_materialization","records":1,
                            "sha256":{"base":previous,"journal":digest(raw),
                                      "intent":digest(ref),"materialized":digest(later)}}))
        return intent, lock, prior, later

    def test_explicit_intent_predecessor_preserves_the_published_old_base_without_repairs(self):
        intent, lock, prior, later = self.pending()
        primary = "--legacy-journal",self.journal,"--legacy-compaction-intent",intent
        r = self.call(self.base,"intent-predecessor",*primary)
        if os.name == "nt":
            self.assertEqual(r.returncode,2)
            self.assertEqual(r.stdout,b"")
            return
        self.assertEqual(r.returncode,0,r.stderr)
        state = json.loads(r.stdout)
        self.assertEqual(state["capture"]["evidence"],"verified_predecessor_materialization")
        self.assertEqual(state["origin"]["world_tick"],7)
        self.assertEqual(state["origin"]["archive_source_sha256"],hashlib.sha256(later).hexdigest())
        self.assertFalse(state["legacy_store_repaired"])
        self.assertEqual(self.base.read_bytes(),prior)
        packet,digest = self.publish("intent-predecessor","--legacy-compaction-intent",intent)
        with self.subTest("implicit mode change is never accepted"):
            replay = self.call(packet,"empty-pair","--handoff-sha256",digest)
            self.assertEqual(replay.returncode,2)
            self.assertEqual(replay.stdout,b"")
        self.assertTrue(intent.exists() and lock.exists())
        for old in (self.base,self.journal,intent,lock):
            old.unlink()
        self.assertEqual(self.call(packet,"intent-predecessor","--handoff-sha256",digest).returncode,0)

    def test_intent_predecessor_refuses_missing_lease_wrong_mode_and_byte_drift(self):
        intent,lock,_,_ = self.pending()
        journal = "--legacy-journal",self.journal
        primary = *journal,"--legacy-compaction-intent",intent
        for mode, flags in (("empty-pair",primary),("intent-predecessor",journal)):
            denied = self.call(self.base,mode,*flags)
            self.assertEqual(denied.returncode,2)
            self.assertEqual(denied.stdout,b"")
        lock.unlink()
        self.assertEqual(self.call(self.base,"intent-predecessor",*primary).returncode,2)
        lock.write_bytes(b"")
        pins = self.pins.read_bytes()
        modified = json.loads(pins)
        modified["sha256"]["intent"] = "0"*64
        self.pins.write_bytes(fixture.dump(modified))
        self.assertEqual(self.call(self.base,"intent-predecessor",*primary).returncode,2)

    def successor(self):
        intent, lock, prior, later = self.pending()
        self.base.write_bytes(later)
        predecessor = self.root / "retained original checkpoint"
        predecessor.write_bytes(prior)
        pins = json.loads(self.pins.read_bytes())
        pins["sha256"]["predecessor"] = pins["sha256"]["base"]
        pins["sha256"]["base"] = hashlib.sha256(later).hexdigest()
        pins["evidence"] = "verified_published_successor"
        self.pins.write_bytes(fixture.dump(pins))
        return intent,lock,predecessor

    def test_explicit_successor_requires_the_real_retained_predecessor_and_published_base(self):
        mode = "successor-with-predecessor"
        intent, lock, predecessor = self.successor()
        args = "--legacy-compaction-intent",intent,"--legacy-compaction-predecessor",predecessor
        checked = self.call(self.base,mode,"--legacy-journal",self.journal,*args)
        if os.name == "nt":
            self.assertEqual(checked.returncode,2)
            self.assertEqual(checked.stdout,b"")
            return
        self.assertEqual(checked.returncode,0,checked.stderr)
        state = json.loads(checked.stdout)
        self.assertEqual(state["capture"]["evidence"],"verified_published_successor")
        self.assertEqual(state["origin"]["world_tick"],7)
        self.assertEqual(state["origin"]["archive_source_sha256"],hashlib.sha256(self.base.read_bytes()).hexdigest())
        packet,digest = self.publish(mode,*args)
        invalid = self.call(packet,mode,"--handoff-sha256",digest,"--legacy-compaction-predecessor",predecessor)
        self.assertEqual(invalid.returncode,2)
        for old in (self.base,self.journal,intent,predecessor,lock):
            old.unlink()
        self.assertEqual(self.call(packet,mode,"--handoff-sha256",digest).returncode,0)

    def test_explicit_successor_refuses_cleared_chain_bad_predecessor_and_method_fallback(self):
        mode = "successor-with-predecessor"
        intent,_,predecessor = self.successor()
        primary = "--legacy-journal",self.journal,"--legacy-compaction-intent",intent
        wrong = self.call(self.base,mode,*primary)
        self.assertEqual(wrong.returncode,2)
        self.assertEqual(wrong.stdout,b"")
        self.assertEqual(self.call(self.base,"intent-predecessor",*primary).returncode,2)
        prior = predecessor.read_bytes()
        predecessor.write_bytes(prior+b" ")
        opts = (*primary,"--legacy-compaction-predecessor",predecessor)
        self.assertEqual(self.call(self.base,mode,*opts).returncode,2)
        predecessor.write_bytes(prior)
        self.journal.write_bytes(b"")
        rejected = self.call(self.base,mode,*opts)
        self.assertEqual(rejected.returncode,2)
        self.assertEqual(rejected.stdout,b"")
        self.assertTrue(intent.exists())

    @unittest.skipUnless(os.environ.get("SIMUMONDE_LINEAGE_CLOCK_BIN"), "native clock binary not configured")
    def test_rotation_receiver_verifies_real_fresh_native_bytes_until_the_first_advance(self):
        mode = "empty-pair"
        packet,pin = self.publish(mode)
        for old in (self.base,self.journal):
            old.unlink()
        destination = self.root / "fresh neutral"
        reference = self.root / "native init reference"
        binary=Path(os.environ["SIMUMONDE_LINEAGE_CLOCK_BIN"]).resolve()
        expected = "--handoff-sha256",pin
        prepared = self.call(packet,mode,*expected,"--materialize-clock",destination)
        self.assertEqual(prepared.returncode,0,prepared.stderr)

        def native(*args):
            r = subprocess.run([binary,*args], cwd=self.root, capture_output=True, check=False, timeout=30)
            self.assertEqual(r.returncode,0,r.stderr)
            return json.loads(r.stdout)

        fresh = native("init",reference)
        self.assertEqual(fresh["counters"]["ticks"],0)
        self.assertEqual(reference.read_bytes(),destination.read_bytes())
        verified = self.call(packet,mode,*expected,"--verify-clock",destination)
        self.assertEqual(verified.returncode,0,verified.stderr)
        self.assertTrue(json.loads(verified.stdout)["receiving_clock_checked"])
        self.assertEqual(json.loads(verified.stdout)["rotation_cut"]["origin"]["world_tick"],7)
        native("advance",destination,"neutral_rotation_key_01","100")
        self.assertEqual(native("status",destination)["counters"]["ticks"],1)
        native("advance",destination,"neutral_rotation_key_01","100")
        self.assertEqual(native("status",destination)["counters"]["ticks"],1)
        r = self.call(packet,mode,*expected,"--verify-clock",destination)
        self.assertEqual(r.returncode,2,r.stderr)
        self.assertEqual(r.stdout,b"")
