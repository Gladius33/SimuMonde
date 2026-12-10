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

    def test_removing_an_experiment_can_reverse_but_never_refits(self):
        from growth_robustness import omission_envelope
        rows = [row("a", (1,), (2.,), (0.,), (0.,)),
                row("a", (2,), (2.,), (0.,), (0.,)),
                row("b", (1,), (0.,), (3.,), (0.,))]
        report = omission_envelope(rows)
        first = report["pairs"][0]
        self.assertEqual(first["one_experiment_removed"],
                         {"cases": 2, "minimum": -2., "maximum": 3.,
                          "positive": 1, "negative": 1, "ties": 0})
        self.assertEqual(first["one_animal_removed"],
                         {"cases": 3, "minimum": -2., "maximum": .5,
                          "positive": 2, "negative": 1, "ties": 0})
        self.assertEqual(omission_envelope(rows[:2])["pairs"][0]["one_experiment_removed"],
                         {"cases": 0, "status": "no-observed-complement"})

    def test_schedule_comparison_has_no_approximate_match_or_imputed_animals(self):
        from audit_growth_robustness import exact_shared_schedules
        def equal(group, days):
            return row(group, days, *((1.,) * len(days) for _ in MODELS))

        left = [equal("a", (1,)), equal("a", (1, 2))]
        right = [equal("b", (1, 2)), equal("b", (1, 3))]
        result = exact_shared_schedules(left, right)
        self.assertEqual([x["exact_observed_days"] for x in result["shared"]], [[1, 2]])
        self.assertEqual(result["llc_animals_without_a_matching_schedule"], 1)
        self.assertEqual(result["ebos_animals_without_a_matching_schedule"], 1)

    def test_growth_robustness_cli_refuses_unpinned_input_without_output(self):
        from pathlib import Path
        import subprocess
        import sys
        import tempfile
        with tempfile.TemporaryDirectory() as work:
            source = Path(work) / "not-the-source"
            source.write_bytes(b"ID,Time,Vol\n1,1,1\n")
            script = Path(__file__).with_name("audit_growth_robustness.py")
            result = subprocess.run([sys.executable, "-B", str(script), "--llc", str(source),
                                     "--ebos", str(source)], capture_output=True, check=False)
            self.assertEqual((result.returncode, result.stdout), (2, b""))
            self.assertIn(b"both exact pinned public source files", result.stderr)


if __name__ == "__main__":
    unittest.main()
