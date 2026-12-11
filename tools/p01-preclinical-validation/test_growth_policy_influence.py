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
