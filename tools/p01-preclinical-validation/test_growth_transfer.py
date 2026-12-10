import math
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from audit_ebos import MODELS
from audit_growth_transfer import ebos_rows, llc_rows
from growth_transfer import SubjectErrors, calibration_radius, evaluate_transfer, subject_errors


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

    def test_growth_envelope_transfer_does_not_recalibrate_on_target_or_hide_missing_horizons(self):
        def row(group, days, scores):
            return SubjectErrors(group, days, {name: scores for name in MODELS})

        calibration = [row("source", (1, 2), (0.25, 0.25)) for _ in range(9)]
        target = [row("target-a", (1, 3), (0.125, 0.5)), row("target-b", (1,), (0.25,))]
        result = evaluate_transfer(calibration, target)
        self.assertEqual(result["target_days_absent_from_source"], [3])
        m = result["models"]["exponential"]
        self.assertEqual(m["source_calibration"]["radius_log_volume"], 0.25)
        self.assertEqual(m["target_observed"]["animals_all_observed_days_inside"], 1)
        self.assertEqual(m["target_observed"]["by_day_from_last_fit_measurement"]["3"],
                         {"observations": 1, "inside": 0})
        self.assertEqual(m["target_by_experiment"]["target-a"]["animals_all_observed_days_inside"], 0)
        self.assertEqual(evaluate_transfer(calibration[:8], target)["models"]["exponential"],
                         {"status": "insufficient-calibration-animals"})
        with self.assertRaises(ValueError):
            evaluate_transfer(calibration, [])

    def test_same_day_transfer_does_not_borrow_other_days_or_score_missing_targets(self):
        from growth_transfer import day_specific_transfer
        def row(day, error):
            return SubjectErrors("experiment", (day,), {model: (error,) for model in MODELS})
        source = [row(1, .2)] * 9 + [row(3, 5.)] * 8
        target = [row(1, .3), row(3, 3.)]
        days = day_specific_transfer(source, target)
        m = days[0]["models"]["exponential"]
        self.assertEqual(m["source_calibration"]["radius_log_volume"], .2)
        self.assertEqual(m["target_observed"]["animals_all_observed_days_inside"], 0)
        self.assertEqual(days[2]["models"]["exponential"]["status"], "insufficient-calibration-animals")
        self.assertEqual(days[1]["status"], "no-observed-target-animals")
        self.assertNotIn("models", days[1])

    def test_schedule_transfer_requires_exact_schedule_not_a_superset(self):
        from growth_transfer import schedule_specific_transfer
        def row(days, scores):
            return SubjectErrors("experiment", days, {model: scores for model in MODELS})
        source = [row((1, 2), (.1, 4.))] * 20 + [row((1,), (.2,))] * 8
        target = [row((1,), (.15,)), row((1, 2), (.3, 1.)), row((2,), (.1,))]
        schedules = {tuple(r["exact_observed_days"]): r for r in schedule_specific_transfer(source, target)}
        self.assertEqual(schedules[(1,)]["source_animals"], 8)
        self.assertEqual(schedules[(1,)]["models"]["exponential"]["status"],
                         "insufficient-calibration-animals")
        self.assertEqual(schedules[(2,)]["source_animals"], 0)
        m = schedules[(1, 2)]["models"]["exponential"]
        self.assertEqual(m["source_calibration"]["radius_log_volume"], 4.)
        self.assertEqual(m["target_observed"]["animals_all_observed_days_inside"], 1)

    def test_aligned_growth_transfer_is_opt_in_and_keeps_original_summary(self):
        from audit_growth_transfer import _direction
        row = SubjectErrors("experiment", (1, 2), {model: (.1, .2) for model in MODELS})
        baseline = _direction([row] * 9, [row], False)
        result = _direction([row] * 9, [row], True)
        self.assertEqual(len(result.pop("same_day")), 5)
        schedules = result.pop("same_observed_schedule")
        self.assertEqual(len(schedules), 1)
        self.assertEqual(schedules[0]["exact_observed_days"], [1, 2])
        self.assertEqual(result, baseline)

    def test_growth_envelope_cli_rejects_unpinned_sources_without_partial_output(self):
        with tempfile.TemporaryDirectory() as root:
            invalid = Path(root) / "not-the-source"
            invalid.write_text("ID,Time,Vol\n1,1,1\n", encoding="ascii")
            script = Path(__file__).with_name("audit_growth_transfer.py")
            result = subprocess.run([sys.executable, "-B", str(script), "--llc", str(invalid),
                                     "--ebos", str(invalid), "--align-observed-horizons"], capture_output=True, check=False)
            self.assertEqual(result.returncode, 2)
            self.assertEqual(result.stdout, b"")
            self.assertIn(b"both exact pinned public source files", result.stderr)

    def test_growth_envelope_adapters_keep_only_eligible_observed_days(self):
        five = [(i, 2.0 ** i) for i in range(1, 6)]
        self.assertEqual(len(llc_rows({1: five, 2: five + [(11, 42.0)]})), 0)
        control = [(i + 15, vol) for i, vol in five] + [(22, 256.0)]
        rows = ebos_rows([("eligible", control), ("marker", [(1, "not numeric")])])
        self.assertEqual(len(rows), 1)
        self.assertEqual(rows[0].group, "eligible")
        self.assertEqual(rows[0].horizons, (2,))


class MatchedHorizonAuditTests(unittest.TestCase):
    def test_matched_horizons_does_not_confuse_different_animals_for_longitudinal_change(self):
        from growth_horizons import matched_horizons
        from growth_transfer import SubjectErrors
        from audit_ebos import MODELS
        def row(h, v):
            return SubjectErrors("experiment", h, {model: v for model in MODELS})
        rows = [row((1, 5), (1., 3.)), row((1,), (9.,)), row((5,), (20.,)),
                row((1, 5), (2., 1.))]
        d = next(r for r in matched_horizons(rows) if (r["near_day"], r["far_day"]) == (1, 5))
        self.assertEqual(d["animals_with_both_days"], 2)
        self.assertEqual((d["animals_with_near_day"], d["animals_with_far_day"]), (3, 3))
        for values in d["models"].values():
            self.assertEqual(values["near_mean_absolute_log_error"], 1.5)
            self.assertEqual(values["far_mean_absolute_log_error"], 2.0)
            self.assertEqual(values["mean_within_animal_error_change"], .5)
            self.assertAlmostEqual(values["unmatched_difference_of_means"], 4.)
            self.assertEqual(values["animals_with_increased_error"], 1)
        none = next(r for r in matched_horizons(rows) if (r["near_day"], r["far_day"]) == (2, 4))
        self.assertEqual(none["status"], "no-observed-pairs")
        self.assertNotIn("models", none)


class GroupedHorizonAuditTests(unittest.TestCase):
    def test_grouped_horizon_audit_exposes_overlap_and_refuses_unpinned_sources(self):
        import subprocess
        import sys
        import tempfile
        from pathlib import Path
        from audit_growth_horizons import cohort
        from growth_transfer import SubjectErrors
        from audit_ebos import MODELS
        def row(group, observations):
            return SubjectErrors(group, observations, {model: (0.25,) * len(observations) for model in MODELS})
        report = cohort([row("two-days", (1, 2)), row("one-day", (1,))], "doi", "pin")
        self.assertEqual(report["eligible_animals"], 2)
        self.assertEqual(report["pooled"][0]["animals_with_both_days"], 1)
        self.assertEqual(report["by_experiment"]["one-day"][0]["status"], "no-observed-pairs")
        with tempfile.TemporaryDirectory() as work:
            bad = Path(work) / "wrong"
            bad.write_bytes(b"not an author-published dataset")
            cli = Path(__file__).with_name("audit_growth_horizons.py")
            run = subprocess.run((sys.executable, "-B", cli, "--llc", bad, "--ebos", bad),
                                 capture_output=True, check=False, timeout=10)
            self.assertEqual((run.returncode, run.stdout), (2, b""))
            self.assertNotIn(str(bad).encode(), run.stderr)


if __name__ == "__main__":
    unittest.main()
