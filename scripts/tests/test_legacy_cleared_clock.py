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
