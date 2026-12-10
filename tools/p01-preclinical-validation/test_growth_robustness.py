import unittest

from audit_ebos import MODELS
from growth_robustness import pairwise_agreement
from growth_transfer import SubjectErrors


def row(group, days, *errors):
    return SubjectErrors(group, days, dict(zip(MODELS, errors, strict=True)))


class Robustness(unittest.TestCase):
    def test_paired_weighting_can_reverse_without_losing_animal_counts(self):
        rows = [row("a", (1, 2, 3), (0., 0., 0.), (1., 1., 1.), (0., 0., 0.)),
                row("b", (1,), (2.,), (0.,), (2.,))]
        report = pairwise_agreement(rows)
        self.assertEqual((report["animals"], report["observations"]), (2, 4))
        first = report["pairs"][0]
        self.assertEqual(first["mean_comparison_minus_baseline_per_animal"], -0.5)
        self.assertEqual(first["mean_comparison_minus_baseline_per_observation"], 0.25)
        self.assertEqual((first["animals_lower_error"], first["animals_higher_error"]), (1, 1))
        self.assertEqual(report["pairs"][1]["animals_equal_error"], 2)

    def test_incomplete_measurements_are_refused_instead_of_truncated(self):
        with self.assertRaises(ValueError):
            pairwise_agreement([row("a", (1, 2), (0.,), (1., 1.), (0., 0.))])
        self.assertEqual(pairwise_agreement([])["status"], "no-observed-pairs")
