"""Portable mathematical contract tests; no SciPy, native code or vendor files."""
from copy import deepcopy
from types import SimpleNamespace
import unittest

from independent_transport_model import compile_arithmetic, interpret, STATE_IDS, OBSERVER_IDS
from independent_transport_solver import simulate
from test_osp_transport_reference import small_fixture
from verify_independent_transport import compare, NATIVE_ENVELOPE


class IndependentTransport(unittest.TestCase):
    def test_independent_transport_compiles_only_known_anonymous_arithmetic(self):
        bindings={"A":("state",3),"V":("parameter",1)}
        expression=compile_arithmetic("(-A + 7,5) / V",bindings)
        self.assertEqual(interpret(expression,lambda kind,i: {3:1.5,1:2.}[i]),3.)
        for unsupported in ("Q + A", "A < V", "A**2", "A.real", "[1,2]", "nan"):
            with self.assertRaises(ValueError):
                compile_arithmetic(unsupported,bindings)

    def test_independent_transport_reports_boundary_before_the_separate_restart(self):
        from native_transport_worker import SAMPLE_COUNT
        grid=tuple(sorted([float(1440*i/239) for i in range(240)]+[10.]))
        starts=[]
        state_before=(26.5,)+(0.,)*(len(STATE_IDS)-1)
        state_after=(36.5,)+(0.,)*(len(STATE_IDS)-1)
        case=SimpleNamespace(
            grid=grid,event_time=lambda:10.,initial_state=lambda:state_before,
            after_event=lambda t,state:state_after,observe=lambda t,state:(state[0]*.5,)+(0.,)*(len(OBSERVER_IDS)-1),
        )
        def controlled(fun, span, values, *, t_eval, **_):
            starts.append((span,tuple(values),tuple(t_eval)))
            return SimpleNamespace(success=True,t=t_eval,y=[[amount]*len(t_eval) for amount in values])

        result=simulate(case,controlled,"Radau")
        self.assertEqual(len(result["dates"]),SAMPLE_COUNT)
        self.assertEqual(starts[0][0],(0.,10.))
        self.assertEqual(starts[0][2][-1],10.)
        self.assertEqual(starts[1][0],(10.,1440.))
        self.assertGreater(starts[1][2][0],10.)
        self.assertEqual(result["states"]["3"][2:4],[26.5,36.5])
        self.assertEqual(compare(small_fixture(),result,NATIVE_ENVELOPE)["quantity_samples"],8435)

    def test_independent_transport_fails_closed_on_numeric_or_identity_disagreement(self):
        baseline=small_fixture()
        for change in (
            lambda v:v["states"].pop("3"),
            lambda v:v["states"]["3"].__setitem__(1,24.5),
            lambda v:v["dates"].__setitem__(2,10.01),
            lambda v:v["observers"]["36"].__setitem__(0,True),
        ):
            wrong=deepcopy(baseline)
            change(wrong)
            with self.assertRaises(ValueError):
                compare(baseline,wrong,NATIVE_ENVELOPE)


if __name__=="__main__":
    unittest.main()
