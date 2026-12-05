#!/usr/bin/env python3
"""Check units, cross-term accounting, and faulty factor rejection."""
from decimal import Decimal
from pathlib import Path
import runpy
import unittest

from native_cardiac_factor_diagnostics import decompose


class CardiacFactorDiagnostics(unittest.TestCase):
    def test_native_flow_factor_terms_has_cross_term_and_does_not_infer_cause(self):
        result = decompose(("5.25","75","70"),("5.751","81","71"))
        self.assertEqual(Decimal(result["rate_term_l_min"]), Decimal("0.42"))
        self.assertEqual(Decimal(result["stroke_term_l_min"]), Decimal("0.081"))
        self.assertEqual(Decimal(result["unexplained_residual_l_min"]), 0)
        self.assertFalse(result["model_cause_inferred"])
        self.assertEqual(result["changed"],["cardiac-output","heart-rate","stroke-volume"])
        rate = decompose(("5.25","75","70"),("5.32","76","70"))
        self.assertEqual(Decimal(rate["stroke_term_l_min"]),0)
        self.assertEqual(rate["changed"],["cardiac-output","heart-rate"])
        for bad in (("5.3","0","70"),("5.3","Infinity","70"),("5.3","74","-70"),("5.3","74")):
            with self.assertRaises(ValueError):
                decompose(("5.25","75","70"),bad)


    def test_native_preset_coefficient_matches_binary64_roundtrip(self):
        factor = runpy.run_path(str(Path(__file__).with_name("verify-native-cardiac-factor-audit.py")))["factor_audit"]
        receipt = b"""simumonde-native-fibrosis-factor-audit-v1	pulse-4.4.0	4.4.0	5e29e5b	0.29999999999999999	pulse-default-virtual-support-v1	1000	20	4	sample-before-support	2000
observation	0	0	0.96	70	40	42	5.25	8	75	70
observation	1000	1	0.96	70	40	42	5.25	8	75	70
support	1000	pulse-default-virtual-support-v1
observation	2000	2	0.96	70	40	42	5.25	8	75	70
checkpoint	2000	100
restored	2000	2	0.96	70	40	42	5.25	8	75	70
observation	3000	3	0.96	70	40	42	5.25	8	75	70
restored	3000	3	0.96	70	40	42	5.32	8	76	70
complete	3000	sample-before-support	oxygen-action-accepted
"""
        profile=("female","43","1.68","65")
        observed = factor(receipt,profile,"0.3",1000,2000,(0,1000,2000,3000))
        self.assertEqual(observed["rate_only_change_on_flow_difference"],1)
        with self.assertRaises(ValueError):
            factor(receipt,profile,"0.31",1000,2000,(0,1000,2000,3000))


if __name__ == "__main__":
    unittest.main()
