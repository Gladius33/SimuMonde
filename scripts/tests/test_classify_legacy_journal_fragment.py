"""A frozen standalone journal has continuity metadata but no replay authority."""

import json
import os
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import time
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "import-legacy-economy.py"


def record(seq, previous="a", checksum="b"):
    # Deliberately fake digests: the standalone observer must not claim
    # cryptographic verification or treat its baseline label as a saved base.
    return {"seq": seq, "prev": previous * 64, "hash": checksum * 64,
            "delta": {"private-marker": 831174}}


def encode(*rows):
    return "".join(json.dumps(row) + "\n" for row in rows).encode("ascii")


class JournalFragment(unittest.TestCase):
    def classify(self, raw):
        with tempfile.TemporaryDirectory() as work:
            path = Path(work) / "frozen.journal"
            with path.open("xb") as fixture:
                fixture.write(raw)
                fixture.flush()
                os.fsync(fixture.fileno())
            # NTFS may briefly expose just-closed path metadata that differs
            # from an opened handle. The product correctly refuses the
            # mismatch. Let only that safe refusal settle on this owned
            # immutable test fixture before asserting journal semantics.
            ends = time.monotonic() + 2
            while True:
                result = subprocess.run(
                    [sys.executable, str(SCRIPT), str(path), "--classify-legacy-source"],
                    capture_output=True, timeout=15, check=False,
                )
                report = json.loads(result.stdout)
                if (os.name != "nt" or time.monotonic() >= ends
                        or report.get("reason") != "legacy classification input changed before reading"):
                    break
                self.assertEqual(path.read_bytes(), raw)
                time.sleep(0.05)
            self.assertEqual(result.returncode, 2)
            self.assertFalse(result.stderr)
            for hidden in (b"private-marker", b"831174", b"a" * 64, b"b" * 64):
                self.assertNotIn(hidden, result.stdout)
            self.assertEqual(path.read_bytes(), raw)
            return report

    def test_empty_start_and_suffix_are_not_bases(self):
        for raw, count, coverage in (
            (b"", 0, "empty"),
            (encode(record(1), record(2, "b", "c")), 2, "starts-at-one"),
            (encode(record(2**53 - 2), record(2**53 - 1, "b", "c")), 2, "retained-suffix"),
        ):
            with self.subTest(coverage=coverage):
                report = self.classify(raw)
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
                        or report["reason"] != "legacy classification input changed before reading"):
                    self.assertIn(reason, report["reason"])
                self.assertNotIn("records", report)
                self.assertNotIn("coverage", report)
