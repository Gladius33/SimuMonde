"""Read-only, forward-only, exact chain evidence after old compaction finishes."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

import test_audit_legacy_journal as audit
import test_legacy_clock_rotation as rotation

TOOL = Path(__file__).resolve().parents[1] / "legacy-resumed-clock.py"


def call(base, handoff, digest, before, after):
    return subprocess.run([sys.executable, TOOL, base, "--preclear-handoff", handoff,
                           "--preclear-handoff-sha256", digest, "--before-pins", before,
                           "--after-pins", after], capture_output=True, timeout=25)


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
        base_raw = self.base.read_bytes()
        sha = lambda data: hashlib.sha256(data).hexdigest()
        start = sha(base_raw)
        fields = {"tickCount":tick, "time":time}
        delta = {"fields":fields,"arrays":{}}
        journal = audit.dump({"seq":1,"prev":start,"delta":delta,
                              "hash":sha(audit.dump([1,start,delta]))}) + b"\n"
        self.journal.write_bytes(journal)
        expected = audit.dump(json.loads(base_raw) | fields)
        self.after.write_bytes(audit.dump({"schema":"simumonde-legacy-journal-pins-v1",
                                           "evidence":"verified_frozen_pair","records":1,
                                           "sha256":{"base":start,"journal":sha(journal),
                                                     "materialized":sha(expected)}}))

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
