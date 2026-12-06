import json
import unittest

from evaluate import canonical, receipt, verify
from inert_exchange import SCHEMA, parse, reference, sbml, verify_rows

REQUEST = (SCHEMA + "\ninitial-inert-amount\t64\t8\nforward-rate-per-sec\t0.12\n"
           "sample-ms\t0\nsample-ms\t500\nsample-ms\t1300\nsample-ms\t2500\n").encode()


class InertSolverTest(unittest.TestCase):
    def test_inert_reference_counts_and_validates_actual_numeric_rows(self):
        c = parse(REQUEST)
        rows = reference(c)
        self.assertIn('id="inert_transfer"',sbml(c))
        good = canonical(receipt(REQUEST,rows))
        self.assertEqual(verify(good)[1]["reference_check"]["compared_points"],4)
        edited = json.loads(good)
        t,a,b = edited["rows"][2]
        edited["rows"][2] = [t,a+1,b-1]
        with self.assertRaises(ValueError):
            verify(canonical(edited))
        with self.assertRaises(ValueError):
            verify_rows(c,[*rows[:-1],(rows[-1][0],float("nan"),4.)])

    def test_inert_parser_does_not_accept_model_files_urls_or_clinical_inputs(self):
        for raw in (REQUEST.replace(b"0.12",b"1e9"), REQUEST.replace(b"1300",b"0500"),
                    REQUEST + b"model\thttps://example.invalid/a.sbml\n",
                    REQUEST.replace(b"initial-inert-amount",b"patient-mass")):
            with self.assertRaises(ValueError):
                parse(raw)


    def test_inert_reference_program_preserves_stock_during_pause_and_resumes(self):
        from inert_exchange import reference
        request = (b"simumonde-inert-exchange-program-v1\ninitial-inert-amount\t4\t8\n"
                   b"forward-rate-per-sec\t0.27\nchange-rate\t500\t0\nchange-rate\t1000\t1.3\n"
                   b"sample-ms\t0\nsample-ms\t500\nsample-ms\t700\nsample-ms\t1000\nsample-ms\t1400\n")
        case = parse(request)
        points = reference(case)
        self.assertEqual(points[1][1:],points[2][1:])
        self.assertEqual(points[2][1:],points[3][1:])
        self.assertLess(points[-1][1],points[3][1])
        self.assertTrue(all(abs(a+b-12)<1e-12 for _,a,b in points))
        for bad in (request.replace(b"change-rate\t500",b"change-rate\t499"),
                    request.replace(b"change-rate\t1000",b"change-rate\t1400"),
                    request.replace(b"change-rate\t500\t0",b"change-rate\t500\tNaN")):
            with self.assertRaises(ValueError):
                parse(bad)

if __name__ == "__main__":
    unittest.main()
