"""Isolated historical oracle for archive test 36; never opens user saves."""

import importlib.util
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]


@unittest.skipUnless(os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "private reference not supplied")
class ArchivedReceiptRestart(unittest.TestCase):
    def test_exact_pinned_historical_positive_receipt_restart_and_conflict(self):
        spec = importlib.util.spec_from_file_location(
            "archive_reference", ROOT / "scripts" / "verify-reference-browser.py"
        )
        archive = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(archive)
        name = "receipt survives restart and returns original positive result; conflicting payload rejected"
        with tempfile.TemporaryDirectory() as directory:
            reference = archive.extract_reference(
                Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), Path(directory)
            )
            result = subprocess.run(
                ["node", "--test", "--test-reporter=tap", f"--test-name-pattern=^{name}$", "tests/command-receipts.test.mjs"],
                cwd=reference, capture_output=True, timeout=15, check=False,
                env={key: value for key, value in os.environ.items()
                     if not key.upper().startswith("NODE_")},
            )
        self.assertEqual(result.returncode, 0, "private archived receipt oracle failed")
        self.assertIn(b"# pass 1", result.stdout)
        self.assertIn(b"# fail 0", result.stdout)
