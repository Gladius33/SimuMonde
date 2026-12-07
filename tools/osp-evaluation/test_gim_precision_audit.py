import copy
import unittest

from gim_precision_profiles import precision
from gim_sealed_reference import OBSERVERS,POINTS
from run_gim_precision_audit import band_decision, more_precise_consistency

EXAMPLE = b'''<Simulation xmlns="http://www.systems-biology.com">
<FormulaList><ExplicitFormula id="28623"><Equation>1E-09</Equation></ExplicitFormula>
<ExplicitFormula id="28625"><Equation>0.0001</Equation></ExplicitFormula>
<ExplicitFormula id="45"><Equation>1E-09</Equation></ExplicitFormula></FormulaList>
<ParameterList><P id="28624" formulaId="28623"/><P id="28626" formulaId="28625"/></ParameterList>
<Solver><AbsTol id="28624"/><RelTol id="28626"/></Solver>
</Simulation>'''


class GimPrecisionAuditTest(unittest.TestCase):
    def test_only_the_two_bound_solver_literals_can_be_changed(self):
        self.assertEqual(precision(EXAMPLE,"published"),(EXAMPLE,(1e-9,1e-4)))
        new,tol=precision(EXAMPLE,"diagnostic-100x")
        self.assertEqual(tol,(1e-11,1e-6))
        self.assertIn(b'<ExplicitFormula id="45"><Equation>1E-09</Equation>',new)
        self.assertEqual(precision(EXAMPLE,"diagnostic-1000x")[1],(1e-12,1e-7))

    def test_invalid_solver_alias_dynamic_formula_and_profile_are_refused(self):
        for raw,mode in ((EXAMPLE,"arbitrary"),(EXAMPLE.replace(b'<AbsTol id="28624"',b'<AbsTol id="45"'),"diagnostic-100x"),
                         (EXAMPLE.replace(b'<Equation>1E-09</Equation>',b'<Equation>state * 1E-09</Equation>',1),"published")):
            with self.subTest(mode=mode),self.assertRaises(ValueError):
                precision(raw,mode)

    def test_default_refusal_and_two_finite_convergent_diagnostics_are_distinct(self):
        source={k:{"numerical_meal_restart_comparison_passed":k!="published"}
                for k in ("published","diagnostic-100x","diagnostic-1000x")}
        one={k:dict.fromkeys(OBSERVERS,0.) for k in ("continuous-meal","warm-meal")}
        self.assertTrue(band_decision(source,one))
        bad=copy.deepcopy(one)
        bad["warm-meal"]["insulin"]=0.002
        self.assertFalse(band_decision(source,bad))
        source["diagnostic-100x"]["numerical_meal_restart_comparison_passed"]=False
        self.assertFalse(band_decision(source,one))

    def test_cross_precision_comparison_refuses_the_wrong_grid_or_nonfinite_value(self):
        one={k:{name:[1.]*POINTS for name in OBSERVERS}
             for k in ("continuous-meal","warm-meal")}
        self.assertEqual(more_precise_consistency(one,one)["warm-meal"]["insulin"],0)
        for modification in ("length","finite"):
            out=copy.deepcopy(one)
            if modification=="length":
                out["warm-meal"]["insulin"].pop()
            else:
                out["warm-meal"]["insulin"][0]=float("nan")
            with self.assertRaises(ValueError):
                more_precise_consistency(one,out)


if __name__=="__main__":
    unittest.main()
