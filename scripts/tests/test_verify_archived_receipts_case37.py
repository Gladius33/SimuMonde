"""Portable fail-closed witness checks, without the private archive."""
from pathlib import Path
import runpy
import unittest

CHECKER = runpy.run_path(str(Path(__file__).resolve().parents[1] / "verify-archived-receipts-case37.py"))


class Case37Witness(unittest.TestCase):
    def witness(self):
        return [CHECKER["START"], *CHECKER["PREAMBLE"],
                *[f"row\ttransaction-{value:08d}\t{value}" for value in range(1, 1025)],
                CHECKER["END"]]

    def test_strips_only_the_native_test_runner_envelope(self):
        lines = self.witness()
        archived = ("\n".join(lines) + "\n").encode("ascii")
        wrapped = b"running 1 test\n" + archived + b"test result: ok\n"
        self.assertEqual(CHECKER["parse_trace"](archived, standalone=True),
                         CHECKER["parse_trace"](wrapped, standalone=False))
        with self.assertRaises(ValueError):
            CHECKER["parse_trace"](wrapped, standalone=True)

    def test_rejects_bad_fifo_values_and_duplicate_markers(self):
        lines = self.witness()
        for bad in ([*lines[:10], lines[9], *lines[11:]],
                    [CHECKER["START"], *lines], lines[:-2] + [CHECKER["END"]],
                    [*lines[:6], "duplicate-rejected\tfalse", *lines[7:]]):
            with self.subTest(length=len(bad)), self.assertRaises(ValueError):
                CHECKER["parse_trace"](("\n".join(bad) + "\n").encode("ascii"), standalone=True)


if __name__ == "__main__":
    unittest.main()
