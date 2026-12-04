"""Portable negative and schema checks without the private reference archive."""

from pathlib import Path
import runpy
import tempfile
import unittest
import zipfile


CHECKER = runpy.run_path(str(Path(__file__).resolve().parents[1] / "verify-archived-clock-differential.py"))
HEADER = "\t".join(CHECKER["HEADER"])
SCHEMA = CHECKER["SCHEMA"]


class ClockDifferentialChecks(unittest.TestCase):
    def row(self, payload):
        return f"{SCHEMA}\n{HEADER}\n{payload}\n".encode("ascii")

    def test_schema_rejects_bad_operands_and_metrics(self):
        parse = CHECKER["parse_trace"]
        ops = [("advance", 100)]
        good = "advance\t100\t1\t1\t1\t0\t0\t0\t0\t0"
        self.assertEqual(parse(self.row(good), ops), [["advance", 100.0, 1, 1, 1, 0., 0., 0., 0, 0]])
        for fail in (
            good.replace("advance", "freeze"),
            good.replace("\t100\t", "\t99\t"),
            good.replace("\t1\t", "\t01\t", 1),
            good.replace("\t0\t", "\tnan\t", 1),
            good.replace("\t0\t", "\t-1\t", 1),
        ):
            with self.subTest(fail=fail), self.assertRaises(ValueError):
                parse(self.row(fail), ops)
        with self.assertRaises(ValueError):
            parse(self.row(good) + b"\n", ops)

    def test_wrong_pinned_archive_is_rejected_before_member_access(self):
        with tempfile.TemporaryDirectory() as work:
            archive = Path(work) / "not-the-pin.zip"
            with zipfile.ZipFile(archive, "w") as wrong:
                wrong.writestr(CHECKER["MODULE"], "a different source is not executed")
            with self.assertRaisesRegex(ValueError, "does not match the pinned"):
                CHECKER["pinned_scheduler"](archive)

    def test_four_case_ids_and_distinct_cadences_are_declared(self):
        cases = CHECKER["request_cases"]()
        self.assertEqual(sorted(cases), ["246", "247", "248", "249"])
        self.assertEqual([len(x[1]) for x in cases["249"]], [101, 201])
        self.assertEqual(cases["249"][0][1][-1], cases["249"][1][1][-1])


if __name__ == "__main__":
    unittest.main()
