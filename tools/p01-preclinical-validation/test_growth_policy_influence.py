import math
import unittest

from growth_frozen_decay import AnimalSplit, DECAYS, choose_source_decay
from growth_models import fit_growth
from growth_policy_influence import source_omission_policies


def fixture(policies):
    result = []
    for decay in policies:
        fit = tuple((d, 60 + d * 17) for d in range(1, 6))
        model = fit_growth(fit, (decay,))
        outcome = tuple((d, math.exp(model.predicted_log_volume(d))) for d in range(6, 9))
        result.append(AnimalSplit(fit, outcome))
    return tuple(result)


class SourceOmission(unittest.TestCase):
    def test_exact_source_complements_select_only_from_retained_animals(self):
        source = fixture((0.05, 0.06, 0.07, 0.12))
        report = source_omission_policies(source)
        expected = {}
        for omitted in range(len(source)):
            retained = source[:omitted] + source[omitted + 1:]
            decay = choose_source_decay(retained)["selected_decay_per_day"]
            expected[decay] = expected.get(decay, 0) + 1
        self.assertEqual(report["retained_source_decays"], tuple(sorted(expected.items())))
        self.assertEqual(report["full_source_decay"], choose_source_decay(source)["selected_decay_per_day"])
        self.assertTrue(all(decay in DECAYS for decay, _ in expected.items()))
        self.assertGreaterEqual(report["omitted_source_mean_error"], 0)

    def test_small_complement_is_refused_and_source_order_does_not_change_results(self):
        source = fixture((0.05, 0.06, 0.07))
        self.assertEqual(source_omission_policies(source), source_omission_policies(source[::-1]))
        with self.assertRaises(ValueError):
            source_omission_policies(source[:2])


class TargetPolicyEnvelope(unittest.TestCase):
    def test_target_outcome_changes_scores_not_policy_or_case_count(self):
        from growth_policy_influence import target_policy_envelope

        policy = {"source_animals": 3, "retained_source_decays": ((0.0, 1), (0.12, 2))}
        a = target_policy_envelope(fixture((0.05, 0.06, 0.07)), policy)
        b = target_policy_envelope(fixture((0.02, 0.03, 0.04)), policy)
        self.assertNotEqual(a["error_delta_ranges"], b["error_delta_ranges"])
        for report in (a, b):
            self.assertEqual((report["target_animals"], report["target_observations"]), (3, 9))
            self.assertFalse(report["target_outcomes_used_to_tune_source_policy"])
            self.assertEqual([(r["decay_per_day"], r["source_omissions"]) for r in report["policies"]],
                             [(0, 1), (0.12, 2)])
            self.assertFalse(report["error_delta_ranges"]["fixed_minus_exponential"]
                             ["all_omitted_source_variants_improve"])

    def test_duplicated_or_missing_source_omissions_are_refused(self):
        from growth_policy_influence import target_policy_envelope

        for counts in (((0.12, 1), (0.12, 2)), ((0.12, 2),), ((0.1234, 3),)):
            with self.assertRaises(ValueError):
                target_policy_envelope(fixture((0.08, 0.09)),
                                       {"source_animals": 3, "retained_source_decays": counts})


class AuditInterface(unittest.TestCase):
    def test_policy_influence_cli_rejects_untrusted_inputs_without_partial_result(self):
        from pathlib import Path
        import subprocess
        import sys
        import tempfile

        tool = Path(__file__).with_name("audit_growth_policy_influence.py")
        with tempfile.TemporaryDirectory() as root:
            data = Path(root) / "not-the-pinned-input"
            data.write_bytes(b"synthetic")
            run = subprocess.run([sys.executable, "-B", tool, "--llc", data, "--ebos", data],
                                 capture_output=True, timeout=15)
            self.assertEqual((run.returncode, run.stdout, data.read_bytes()), (2, b"", b"synthetic"))


if __name__ == "__main__":
    unittest.main()
