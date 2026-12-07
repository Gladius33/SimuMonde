import math
import unittest

from gim_warm_state import Plan, compare, seed, state_digest


class WarmStateTest(unittest.TestCase):
    def plan(self, signed=True):
        return Plan(b'<Simulation><VariableList>'
                    b'<V id="7" value="0" /><V id="8" initialValueFormulaId="42" />'
                    b'</VariableList></Simulation>',{7:(signed,"test","unit")},frozenset({8}))

    def test_literal_only_warm_seed_preserves_signed_state_exactly(self):
        plan=self.plan()
        x=seed(plan,{7:-1.25e-10})
        self.assertIn(b'initialValueFormulaId="42"',x)
        self.assertNotEqual(state_digest({7:-1.25e-10}),state_digest({7:0.0}))
        self.assertEqual(float(x.split(b'value="')[1].split(b'"')[0]),-1.25e-10)

    def test_refuses_missing_formula_overwrite_and_nonfinite_or_disallowed_sign(self):
        for plan,values in ((self.plan(),{}),(self.plan(),{7:2.0,8:3.0}),
                            (self.plan(),{7:math.inf}),(self.plan(False),{7:-1.0})):
            with self.subTest(values=values),self.assertRaises(ValueError):
                seed(plan,values)

    def test_selected_observer_aligned_by_explicit_1000_minute_frontier(self):
        full=[float(n) for n in range(1301)]
        answer=compare(full,full[1000:],full[:301])
        self.assertTrue(answer["in_band"] and answer["unseeded_prefix_byte_exact"])
        self.assertEqual(answer["points"],301)
        wrong=compare(full,full[999:1300],full[:301])
        bumped=list(full[1000:])
        bumped[0]-=5.0
        self.assertFalse(compare(full,bumped,full[:301])["in_band"])
        self.assertNotEqual(wrong["fractional_max_error"],0)


if __name__=="__main__":
    unittest.main()
