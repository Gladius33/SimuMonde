import contextlib
import io
import unittest
from unittest.mock import patch

from gim_meal_rebase import compare_four
from gim_sealed_reference import OBSERVERS
from run_gim_meal_rebase_audit import main


def example():
    return (
        {k:[1.0]*1301 for k in OBSERVERS},
        {k:[1.0]*1001+[2.0]*300 for k in OBSERVERS},
        {k:[1.0]*301 for k in OBSERVERS},
        {k:[1.0]+[2.0]*300 for k in OBSERVERS},
    )


class GimMealRebaseAuditTest(unittest.TestCase):
    def test_event_comparison_rebases_against_both_controls(self):
        outcome=compare_four(*example())
        self.assertTrue(outcome["numerical_meal_restart_comparison_passed"])
        for x in outcome["observables"].values():
            self.assertEqual(x["pre_event_model_difference_points"],0)
            self.assertEqual(x["changed_points_after_relative_meal"],300)
            self.assertTrue(x["match_at_rebased_origin"])

    def test_paired_numeric_failure_cannot_be_hidden_by_passing_control(self):
        a,b,c,d=example()
        d["insulin"][40]+=0.01
        result=compare_four(a,b,c,d)
        self.assertFalse(result["numerical_meal_restart_comparison_passed"])
        self.assertEqual(result["status"],"rejected-numerical-comparison")
        self.assertTrue(result["observables"]["insulin"]["control_in_band"])
        self.assertFalse(result["observables"]["insulin"]["meal_in_band"])

    def test_early_intervention_and_wrong_grid_are_not_equivalent(self):
        a,b,c,d=example()
        b["glucose"][999]=1.01
        attempt=compare_four(a,b,c,d)
        self.assertFalse(attempt["numerical_meal_restart_comparison_passed"])
        self.assertEqual(attempt["observables"]["glucose"]["pre_event_model_difference_points"],1)
        d["glucagon"].pop()
        with self.assertRaises(ValueError):
            compare_four(a,b,c,d)

    def test_strict_cli_rejects_but_retains_a_structured_numerical_audit(self):
        rejected={"numerical_meal_restart_comparison_passed":False,
                  "status":"rejected-numerical-comparison"}
        with patch("run_gim_meal_rebase_audit.run",return_value=rejected),              patch("sys.platform","linux"),              patch("sys.argv",["audit","--operator-model-reference","unused.xml",
                               "--operator-runtime-archive","unused.tgz","--require-agreement"]),              contextlib.redirect_stdout(io.StringIO()) as stdout:
            with self.assertRaises(SystemExit) as ex:
                main()
            self.assertEqual(ex.exception.code,3)
            self.assertIn("rejected-numerical-comparison",stdout.getvalue())


if __name__=="__main__":
    unittest.main()
