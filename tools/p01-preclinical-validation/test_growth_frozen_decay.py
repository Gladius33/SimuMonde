import math
import unittest

from growth_frozen_decay import AnimalSplit, choose_source_decay, errors, transfer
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


    def test_outcome_shift_in_target_never_retunes_source_policy(self):
        source = (generated(0.15), generated(0.15, multiplier=2))
        matched = (generated(0.15), generated(0.15, multiplier=3, future=(6,)))
        shifted = tuple(AnimalSplit(a.prefix, tuple((d, v * 3) for d, v in a.heldout))
                        for a in matched)
        good, changed = transfer(source, matched), transfer(source, shifted)
        self.assertEqual(good["source_policy"], changed["source_policy"])
        self.assertFalse(changed["target_outcomes_used_to_tune_source_policy"])
        self.assertLess(good["target_diagnostics"]["fixed_minus_exponential_per_animal"], 0)
        self.assertGreater(changed["target_diagnostics"]["mean_per_animal_abs_log_error"]["source_fixed_decay"], 1)
        days = good["target_diagnostics"]["by_observed_day"]
        self.assertEqual(days["1"]["observations"], 2)
        self.assertEqual(days["2"], {"observations": 0, "mean_abs_log_error": None})
        self.assertEqual(days["3"]["observations"], 1)

    def test_source_transfer_in_wrong_direction_can_have_worse_target_error(self):
        a = (generated(0.15), generated(0.15, multiplier=2))
        b = (generated(0), generated(0, multiplier=2))
        self.assertGreater(transfer(a, b)["target_diagnostics"]["fixed_minus_exponential_per_animal"], 0)
        self.assertEqual(transfer(b, a)["target_diagnostics"]["fixed_minus_exponential_per_animal"], 0)


    def test_cli_rejects_unpinned_sources_without_partial_forecast(self):
        import subprocess
        import sys
        import tempfile
        from pathlib import Path
        tool = Path(__file__).with_name("audit_growth_frozen_decay.py")
        with tempfile.TemporaryDirectory() as work:
            bad = Path(work) / "not-the-published-file"
            bad.write_bytes(b"synthetic contents")
            result = subprocess.run([sys.executable, "-B", str(tool), "--llc", str(bad), "--ebos", str(bad)],
                                    capture_output=True, timeout=10)
        self.assertEqual((result.returncode, result.stdout), (2, b""))
        self.assertIn(b"both exact pinned sources are required", result.stderr)


if __name__ == "__main__":
    unittest.main()
