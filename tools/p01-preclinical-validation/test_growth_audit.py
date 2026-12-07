import json
import math
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import audit_llc
from growth_models import basis, fit_growth


class GrowthAuditTest(unittest.TestCase):
    def test_exact_exponential_prefix(self):
        fit = fit_growth([(t, math.exp(2 + 0.1 * (t - 1))) for t in range(1, 6)], (0.0,))
        self.assertAlmostEqual(fit.predicted_log_volume(9), 2.8, places=12)
        self.assertAlmostEqual(fit.loss, 0, places=12)

    def test_exact_bounded_family_prefix(self):
        fit = fit_growth([(t, math.exp(1 + 0.25 * basis(t-1, 0.2))) for t in range(1, 6)],
                         (0.0, 0.15, 0.2, 0.25))
        self.assertEqual(fit.decay, 0.2)
        self.assertAlmostEqual(fit.predicted_log_volume(12), 1 + 0.25 * basis(11, 0.2))

    def test_refuses_contradictory_measurements(self):
        fit_args = [(1, 5), (2, 8), (3, 10), (4, 12)]
        for bad in ((4, 13), (6, 0), (6, math.nan), (6, math.inf), (31, 15)):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                fit_growth(fit_args + [bad], (0.0,))

    def test_evaluation_does_not_fit_on_heldout_and_uses_actual_horizons(self):
        prefix = [(1, 10), (2, 20), (3, 40), (4, 80), (5, 160)]
        samples = prefix + [(6, 320), (8, 1280), (11, 42)]
        altered = prefix + [(6, 12), (8, 27), (11, 29)]
        with patch.object(audit_llc, "fit_growth", wraps=fit_growth) as fitting:
            first = audit_llc.evaluate({1: samples})
            second = audit_llc.evaluate({1: altered})
        self.assertEqual(fitting.call_count, 4)
        self.assertTrue(all(call.args[0] == prefix for call in fitting.call_args_list))
        self.assertEqual(first["heldout_observations"], 2)
        baseline = first["metrics"]["exponential"]
        self.assertEqual(set(baseline["by_day_from_last_fit_measurement"]), {"1", "3"})
        self.assertAlmostEqual(baseline["overall"]["mae_log_volume"], 0, places=12)
        self.assertGreater(second["metrics"]["exponential"]["overall"]["mae_log_volume"], 0.1)
        self.assertEqual(first["gompertz_fit_boundaries"], second["gompertz_fit_boundaries"])
        self.assertEqual(first["scope"], "experimental-mouse-natural-growth-only")
        json.dumps(first, allow_nan=False)

    def test_cli_rejects_unpinned_input_without_producing_receipt(self):
        with tempfile.TemporaryDirectory() as folder:
            candidate = Path(folder) / "candidate.txt"
            candidate.write_text("ID,Time,Vol\n1,7,50.0218\n", encoding="ascii")
            result = subprocess.run([sys.executable, "-B", str(Path(audit_llc.__file__)), str(candidate)],
                                    capture_output=True, check=False, timeout=5)
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(result.stdout, b"")
        self.assertIn(b"does not match the pinned public mouse-data revision", result.stderr)


if __name__ == "__main__":
    unittest.main()
