import math
import unittest

from growth_frozen_decay import AnimalSplit, choose_source_decay, errors
from growth_models import basis


def generated(decay, *, multiplier=1, future=(6, 8), observed=None):
    points = tuple((d, multiplier * math.exp(3 + 0.22 * basis(d - 1, decay)))
                   for d in range(1, 6))
    heldout = tuple((d, multiplier * math.exp(3 + 0.22 * basis(d - 1, decay)))
                    for d in future) if observed is None else observed
    return AnimalSplit(points, heldout)


class FrozenGrowthDecay(unittest.TestCase):
    def test_exact_source_grid_recovery_and_exponential_tie_preference(self):
        for decay in (0.0, 0.05, 0.15):
            source = (generated(decay), generated(decay, multiplier=2))
            policy = choose_source_decay(source)
            self.assertEqual(policy["selected_decay_per_day"], decay)
            self.assertLess(policy["source_mean_abs_log_error"], 1e-13)
        same = AnimalSplit(tuple((d, 40) for d in range(1, 6)), ((6, 40),))
        self.assertEqual(choose_source_decay((same, same))["selected_decay_per_day"], 0)

    def test_frozen_growth_points_reject_wrong_order_horizon_and_grid(self):
        good = generated(0.1)
        for heldout in (((5, 2),), ((11, 2),), ((8, 2), (7, 3)), ((6, float("nan")),)):
            with self.assertRaises(ValueError):
                AnimalSplit(good.prefix, heldout)
        with self.assertRaises(ValueError):
            errors(good, 3)
        with self.assertRaises(ValueError):
            choose_source_decay((good,))


if __name__ == "__main__":
    unittest.main()
