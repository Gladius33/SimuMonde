"""A sample-derived contrast for the verified, nonclinical PBPK reference."""

from pathlib import Path
import runpy
import unittest

CHECK = runpy.run_path(str(Path(__file__).resolve().parents[1] / "verify-pbpk-reference-receipt.py"))


class PbpkContrastTests(unittest.TestCase):
    def test_pbpk_contrast_splits_a_zero_crossing_at_its_linear_time(self):
        positive, negative = CHECK["linear_areas"]((3., -1.))
        self.assertEqual((positive, negative), (0.5625, 0.0625))
        self.assertEqual(CHECK["linear_areas"]((-1., 3.)), (positive, negative))
        self.assertEqual(CHECK["linear_areas"]((-0., 0., -0.)), (0., 0.))

    def test_pbpk_contrast_reports_the_earliest_largest_sample_and_preserves_cancellation(self):
        summary = CHECK["solver_contrast"]((1., 1., 1.), (1., 2., 0.))
        self.assertEqual(summary["reference_integral"], 1.)
        self.assertEqual(summary["alternate_integral"], 1.25)
        self.assertEqual(summary["alt_minus_ref_integral"], 0.25)
        self.assertEqual(summary["positive_difference_integral"], 0.375)
        self.assertEqual(summary["negative_difference_integral_magnitude"], 0.125)
        self.assertEqual(summary["largest_absolute_difference_sample"],
                         {"half_model_minute": 1, "alt_minus_ref": 1.})
        inverted = CHECK["solver_contrast"]((1., 2., 0.), (1., 1., 1.))
        self.assertEqual(inverted["alt_minus_ref_integral"], -summary["alt_minus_ref_integral"])
        self.assertEqual(inverted["largest_absolute_difference_sample"],
                         {"half_model_minute": 1, "alt_minus_ref": -1.})
