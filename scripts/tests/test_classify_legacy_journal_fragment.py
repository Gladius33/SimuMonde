"""A frozen standalone journal has continuity metadata but no replay authority."""

import json
import os
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "import-legacy-economy.py"
FIXTURES = SCRIPT.parents[1] / "fixtures"
IDENTITY_REFUSALS = {
    "legacy classification input changed before reading",
    "legacy classification input changed during reading",
    "classification input changed during reading",
}


def record(seq, previous="a", checksum="b"):
    # Deliberately fake digests: the standalone observer must not claim
    # cryptographic verification or treat its baseline label as a saved base.
    return {"seq": seq, "prev": previous * 64, "hash": checksum * 64,
            "delta": {"private-marker": 831174}}


def encode(*rows):
    return "".join(json.dumps(row) + "\n" for row in rows).encode("ascii")


class JournalFragment(unittest.TestCase):
    def classify_path(self, path):
        original = path.read_bytes()
        result = subprocess.run(
            [sys.executable, str(SCRIPT), str(path), "--classify-legacy-source"],
            capture_output=True, timeout=15, check=False,
        )
        self.assertEqual(result.returncode, 2)
        self.assertFalse(result.stderr)
        for hidden in (b"private-marker", b"831174", b"a" * 64, b"b" * 64):
            self.assertNotIn(hidden, result.stdout)
        self.assertEqual(path.read_bytes(), original)
        return json.loads(result.stdout)

    def classify(self, raw):
        with tempfile.TemporaryDirectory() as work:
            path = Path(work) / "frozen.journal"
            with path.open("xb") as fixture:
                fixture.write(raw)
                fixture.flush()
                os.fsync(fixture.fileno())
            return self.classify_path(path)

    def test_empty_start_and_suffix_are_not_bases(self):
        observe = runpy.run_path(str(SCRIPT))["observed_journal_fragment"]
        for raw, count, coverage, fixture in (
            (b"", 0, "empty", None),
            (encode(record(1), record(2, "b", "c")), 2, "starts-at-one", "legacy-journal-fragment-start.journal"),
            (encode(record(2**53 - 2), record(2**53 - 1, "b", "c")), 2, "retained-suffix",
             "legacy-journal-fragment-suffix.journal"),
        ):
            with self.subTest(coverage=coverage):
                self.assertEqual(observe(raw), (count, coverage))
                if fixture is not None:
                    # Positive subprocess acceptance uses already-published
                    # bytes, not a recently allocated NTFS file identity.
                    path = FIXTURES / fixture
                    self.assertEqual(path.read_bytes().splitlines(), raw.splitlines())
                    report = self.classify_path(path)
                else:
                    report = self.classify(raw)
                    if os.name == "nt" and report.get("reason") in IDENTITY_REFUSALS:
                        self.assertEqual(report["disposition"], "refused")
                        self.assertNotIn("records", report)
                        continue
                self.assertEqual(report["disposition"], "requires_base_and_verified_replay")
                self.assertEqual(report["records"], count)
                self.assertEqual(report["coverage"], coverage)
                self.assertIn("no base or record digests verified", report["reason"])

    def test_invalid_late_rows_do_not_emit_partial_coverage(self):
        # Exact byte-level parser semantics do not depend on fixture path
        # and handle metadata being comparable on any particular host.
        migration = runpy.run_path(str(SCRIPT))
        fragment = migration["observed_journal_fragment"]
        error = migration["LegacySourceClassificationError"]
        for raw, reason in (
            (encode(record(3), record(3, "b")), "noncontiguous"),
            (encode(record(3), record(5, "b")), "noncontiguous"),
            (encode(record(3), record(4, "c")), "adjacent predecessor mismatch"),
            (encode(record(3), record(True, "b")), "safe integer"),
            (encode(record(3), record(4.0, "b")), "safe integer"),
            (encode(record(2**53 - 1), record(2**53, "b")), "safe integer"),
            (encode(record(3)) + b"{}\n", "invalid record envelope"),
            (encode(record(3)) + b'{"unfinished":', "incomplete line"),
        ):
            with self.subTest(reason=reason):
                with self.assertRaisesRegex(error, reason):
                    fragment(raw)
                report = self.classify(raw)
                self.assertEqual(report["disposition"], "refused")
                # The CLI may fail closed *earlier* if Windows still
                # disagrees on the identity of this newly written file.
                # This cannot mask a parser regression checked above.
                if (os.name != "nt"
                        or report["reason"] not in IDENTITY_REFUSALS):
                    self.assertIn(reason, report["reason"])
                self.assertNotIn("records", report)
                self.assertNotIn("coverage", report)
