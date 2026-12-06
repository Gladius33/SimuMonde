"""Portable analytic checks for the two distinct refinement axes."""
import unittest
from scalar_refinement_verify import COMPLETE, GRID, HEADER, SCHEMA, exact, verify

REQUEST=SCHEMA+b"\ncoefficient-milli\t250\n"


def wire(milli):
    lines=[HEADER,f"coefficient-milli\t{milli}".encode("ascii")]
    for family,n,steps in GRID:
        values,*_=exact(n,steps,milli)
        prefix=f"row\t{family}\t{n}\t{steps}"
        lines.append((prefix+"".join(f"\t{value:.17f}" for value in values)).encode("ascii"))
    return b"\n".join([*lines,COMPLETE])+b"\n"


class ScalarRefinement(unittest.TestCase):
    def test_refinement_distinguishes_continuum_joint_error_and_fixed_grid_time_error(self):
        for milli in (125,250,500):
            req=REQUEST.replace(b"250",str(milli).encode("ascii"))
            report=verify(req,wire(milli))
            self.assertEqual(report["compared_values"],104)
            self.assertTrue(report["joint_is_not_a_pure_spatial_order_claim"])
            self.assertFalse(report["contains_cells"])
            a,b=(report["references"][k] for k in ("joint","time-only"))
            self.assertNotEqual(a["stages"][0]["reference"],b["stages"][0]["reference"])
            for ratio in a["observed_error_ratios"]:
                self.assertGreater(ratio,3.8)
            for ratio in b["observed_error_ratios"]:
                self.assertGreater(ratio,1.9)

    def test_refinement_rejects_relabelled_shape_and_single_wrong_grid_value(self):
        good=wire(250)
        false=good.replace(b"row\ttime-only\t16\t16",b"row\tjoint\t16\t16")
        with self.assertRaises(ValueError):
            verify(REQUEST,false)
        rows=good.split(b"\n")
        cells=rows[2].split(b"\t")
        cells[4]=b"1.0"
        rows[2]=b"\t".join(cells)
        with self.assertRaisesRegex(ValueError,"native values"):
            verify(REQUEST,b"\n".join(rows))


if __name__=="__main__":
    unittest.main()
