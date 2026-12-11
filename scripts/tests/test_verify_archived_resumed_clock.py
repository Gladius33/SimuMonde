"""Portable refusal test; the real private archive is never bundled."""
from pathlib import Path
import runpy
import tempfile
import unittest

TOOL = Path(__file__).resolve().parents[1] / "verify-archived-resumed-clock.py"
EXTRACT = runpy.run_path(str(TOOL))["extract"]


class ArchiveRefusal(unittest.TestCase):
    def test_archived_resume_refuses_modified_bytes_before_extracting_modules(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            source = root / "not-original.zip"
            source.write_bytes(b"not the pinned archive")
            destination = root / "disposable"
            destination.mkdir()
            with self.assertRaisesRegex(ValueError, "pinned original"):
                EXTRACT(source, destination)
            self.assertEqual(list(destination.iterdir()), [])
            self.assertEqual(source.read_bytes(), b"not the pinned archive")
