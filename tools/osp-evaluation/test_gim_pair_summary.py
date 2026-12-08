"""Independent, synthetic arithmetic fixtures; no model assets needed."""
import unittest

from gim_pair_summary import paired_deltas, sampled_delta_bounds


class PairSummary(unittest.TestCase):
    def test_signed_sample_bounds_ties_and_endpoint(self):
        delta = paired_deltas([3.0]*6, [3.0, 5.0, 1.0, 5.0, 1.0, 2.5], 6)
        self.assertEqual(sampled_delta_bounds(delta),
                         {"minimum": {"minute": 2, "difference": -2.0},
                          "maximum": {"minute": 1, "difference": 2.0},
                          "final": {"minute": 5, "difference": -0.5}})

    def test_wrong_grid_length_or_nonfinite_or_unmatched_origin_fails(self):
        for a,b,n in (([1],[1],1), ([0,1],[1,1],2), ([0,1],[0,float("inf")],2),
                      ([0,1],[0,-1],2), ([0,1],[0,True],2), ([0,1],[0,1],3)):
            with self.subTest(a=a,b=b,n=n), self.assertRaises(ValueError):
                paired_deltas(a,b,n)


if __name__ == "__main__":
    unittest.main()
