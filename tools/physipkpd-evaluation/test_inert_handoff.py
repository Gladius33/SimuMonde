import unittest
from decimal import Decimal as D

from inert_handoff import COMPLETE, REPORT, SCHEMA, SCOPE, oracle, plan, verify

RAW = (SCHEMA + "\ninitial\t8\nretention-ppm\t875000\nhandoff-tick\t4\n").encode()


def archival_check(selected):
    rows = [REPORT, *selected.rows(), SCOPE]
    rows.extend(f"sample\t{tick}\t" + "\t".join(format(v, ".18f") for v in numbers)
                for tick, numbers in enumerate(oracle(selected)))
    rows.append(COMPLETE)
    return ("\n".join(rows) + "\n").encode()


class VerifierTests(unittest.TestCase):
    def test_inert_pkpd_plan_refuses_noncanonical_times_and_any_extra_models(self):
        self.assertEqual(plan(RAW).boundary, 4)
        for bad in (RAW.replace(b"\t4\n", b"\t04\n"), RAW.replace(b"\t4\n", b"\t7\n"),
                    RAW.replace(b"initial", b"patient"), RAW + b"drug\t1\n",
                    RAW.replace(b"875000", b"1000000"), RAW.replace(b"\n", b"\r\n")):
            with self.assertRaises(ValueError):
                plan(bad)

    def test_unitless_oracle_checks_single_handoff_and_zero_matched_control(self):
        request = plan(RAW)
        times = oracle(request)
        early = times[request.boundary]
        self.assertEqual(early[1], D("4.689453125"))
        self.assertEqual(early[3], D("1.17236328125"))
        self.assertEqual(early[6], early[3])
        self.assertTrue(all(v == 0 for v in (*times[3][4:], *times[8][12:])))
        native_contract = archival_check(request)
        self.assertEqual(verify(request, native_contract)["checked_values"], 180)
        for bad in (native_contract.replace(b"sample\t4", b"sample\t5"),
                    native_contract.replace(b"1.172363281250000000", b"1.672363281250000000", 1),
                    native_contract.replace(b"voxel-2", b"voxel-3"),
                    native_contract.replace(b"complete", b"partial"),
                    native_contract.replace(b"0.000000000000000000", b"0.1", 1)):
            with self.assertRaises(ValueError):
                verify(request, bad)


if __name__ == "__main__":
    unittest.main()
