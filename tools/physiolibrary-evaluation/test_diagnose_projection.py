"""Portable diagnostic tests for the unchanged component thresholds."""
import unittest
from diagnose_projection import diagnose
from project_trace import PREFIX, SIGNALS


def trace(step,offset=0.,prefix=""):
    rows=[",".join(["time",*(prefix+s for s in SIGNALS)])]
    for i in range(round(5/step)+1):
        t=i*step
        rows.append(f"{t:.3f},{offset},0,101325,101325")
    return ("\n".join(rows)+"\n").encode("ascii")


class Diagnostic(unittest.TestCase):
    def test_native_component_diagnostic_preserves_failure_and_does_not_weaken_bounds(self):
        direct=trace(0.02)
        fmi=trace(0.005,250.,PREFIX)
        observed=diagnose(direct,fmi,"0.005")
        self.assertFalse(observed["numerical_regression_accepted"])
        self.assertEqual(observed["verified_communication_grid_points"],1001)
        self.assertEqual(observed["original_bounds"]["pressure_Pa"],1.)
        self.assertFalse(observed["clinical_validation"])
        self.assertTrue(diagnose(direct,trace(0.02,0.5,PREFIX),"0.02")["numerical_regression_accepted"])

    def test_native_component_diagnostic_refuses_unsubstantiated_communication_grid(self):
        with self.assertRaisesRegex(ValueError,"communication grid"):
            diagnose(trace(0.02),trace(0.02,0.5,PREFIX),"0.005")


if __name__=="__main__":
    unittest.main()
