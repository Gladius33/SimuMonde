#!/usr/bin/env python3
"""Check units, cross-term accounting, and faulty factor rejection."""
from decimal import Decimal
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


if __name__ == "__main__":
    unittest.main()
