import math
import unittest

from growth_transfer import SubjectErrors, calibration_radius, subject_errors


class OfflineGrowthTransfer(unittest.TestCase):
    def test_growth_envelope_fits_only_the_prefix_and_scores_observed_days(self):
        prefix = [(i, 2.0 ** i) for i in range(1, 6)]
        exact = subject_errors("synthetic", prefix, [(6, 64.0), (8, 256.0)])
        shifted = subject_errors("synthetic", prefix, [(6, 128.0), (8, 256.0)])
        self.assertEqual(exact.horizons, (1, 3))
        self.assertLess(max(exact.by_model["exponential"]), 1e-12)
        self.assertAlmostEqual(shifted.by_model["exponential"][0], math.log(2.0))
        self.assertEqual(shifted.by_model["exponential"][1], exact.by_model["exponential"][1])
        for bad in [[], [(6, float("nan"))], [(6, 1.0), (6, 2.0)], [(11, 42.0)]]:
            with self.assertRaises(ValueError):
                subject_errors("synthetic", prefix, bad)

    def test_growth_envelope_counts_each_animal_once_and_refuses_unavailable_rank(self):
        rows = [SubjectErrors("synthetic", (1, 3), {"exponential": (0.0, float(i))})
                for i in range(1, 21)]
        self.assertIsNone(calibration_radius(rows[:8], "exponential"))
        self.assertEqual(calibration_radius(rows[:9], "exponential"),
                         {"animals": 9, "rank_one_based": 9, "radius_log_volume": 9.0})
        self.assertEqual(calibration_radius(rows, "exponential"),
                         {"animals": 20, "rank_one_based": 19, "radius_log_volume": 19.0})


if __name__ == "__main__":
    unittest.main()
