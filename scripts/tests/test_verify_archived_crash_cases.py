from pathlib import Path
import runpy
import tempfile
import unittest
from unittest.mock import patch

PROOF = runpy.run_path(str(Path(__file__).resolve().parents[1] / "verify-archived-crash-cases.py"))
TAP = ("TAP version 13\n" + "\n".join(f"ok {i} - {name}" for i, name in enumerate(PROOF["NAMES"], 1))
       + "\n1..3\n# tests 3\n# pass 3\n# fail 0\n# cancelled 0\n# skipped 0\n# todo 0\n").encode()


class ArchivedCrashCases(unittest.TestCase):
    def test_exact_historical_verdicts_only(self):
        self.assertEqual(PROOF["parse_tap"](TAP), PROOF["CASES"])
        for bad in (TAP.replace(b"ok 2 -", b"not ok 2 -"), TAP + b"Bail out!\n",
                    TAP.replace(b"checkpoint-synced", b"another-checkpoint"),
                    TAP.replace(b"intent-synced\n", b"intent-synced # SKIP\n"),
                    TAP.replace(b"# fail 0", b"# fail 1"), TAP + b"# fail 0\n",
                    TAP.replace(b"1..3\n", b"1..2\n"),
                    TAP + b"x" * PROOF["BOUND"]):
            with self.subTest(sample=bad[:100]), self.assertRaises(ValueError):
                PROOF["parse_tap"](bad)

    def test_wrong_archive_never_launches_the_historical_runtime(self):
        with tempfile.TemporaryDirectory() as work:
            source = Path(work) / "unexpected.zip"
            source.write_bytes(b"not the retained archive")
            with patch("subprocess.run", side_effect=AssertionError("runtime launched early")) as run:
                with self.assertRaises(ValueError):
                    PROOF["verify"](source)
                run.assert_not_called()
