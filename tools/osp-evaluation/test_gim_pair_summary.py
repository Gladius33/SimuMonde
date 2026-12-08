"""Independent, synthetic arithmetic fixtures; no model assets needed."""
from fractions import Fraction
import unittest

from gim_pair_summary import integrated_delta_area, paired_deltas, sampled_delta_bounds


class PairSummary(unittest.TestCase):
    def test_signed_sample_bounds_ties_and_endpoint(self):
        delta = paired_deltas([3.0]*6, [3.0, 5.0, 1.0, 5.0, 1.0, 2.5], 6)
        self.assertEqual(sampled_delta_bounds(delta),
                         {"minimum": {"minute": 2, "difference": -2.0},
                          "maximum": {"minute": 1, "difference": 2.0},
                          "final": {"minute": 5, "difference": -0.5}})

    def test_split_integrals_against_exact_rational_crossing_oracle(self):
        for grid in ([0, 4, -2, 0, 1, 0], [1, -3, 5, -2], [-3, -3, 0], [0, 0]):
            areas = {1: Fraction(0), -1: Fraction(0)}
            for a, b in zip(grid, grid[1:]):
                x, y = Fraction(a), Fraction(b)
                for sign in areas:
                    lo, hi = sorted((x * sign, y * sign))
                    if lo >= 0:
                        areas[sign] += (lo + hi) / 2
                    elif hi > 0:
                        areas[sign] += hi**2 / (2 * (hi - lo))
            result = integrated_delta_area(grid)
            self.assertAlmostEqual(result["above_zero"], float(areas[1]))
            self.assertAlmostEqual(result["below_zero_magnitude"], float(areas[-1]))
            self.assertAlmostEqual(result["signed_net"], float(areas[1] - areas[-1]))

    def test_large_crossing_is_bounded_and_unrepresentable_area_fails(self):
        self.assertEqual(integrated_delta_area([1e308, -1e308]),
                         {"above_zero": 2.5e307, "below_zero_magnitude": 2.5e307,
                          "signed_net": 0.0})
        with self.assertRaises(ValueError):
            integrated_delta_area([1e308] * 5)

    def test_wrong_grid_length_or_nonfinite_or_unmatched_origin_fails(self):
        for a,b,n in (([1],[1],1), ([0,1],[1,1],2), ([0,1],[0,float("inf")],2),
                      ([0,1],[0,-1],2), ([0,1],[0,True],2), ([0,1],[0,1],3)):
            with self.subTest(a=a,b=b,n=n), self.assertRaises(ValueError):
                paired_deltas(a,b,n)


if __name__ == "__main__":
    unittest.main()
