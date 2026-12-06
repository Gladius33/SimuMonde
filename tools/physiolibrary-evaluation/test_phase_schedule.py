"""Portable phase clock and identity checks without importing or executing an FMU."""
from copy import copy
from fractions import Fraction
from types import SimpleNamespace
import unittest
from phase_schedule import PERIOD, PHASE_FACTORS, phase_grid, timeline, validate_parameters


class PhaseSchedule(unittest.TestCase):
    def test_phase_refinement_keeps_output_grid_and_adds_only_known_local_periodic_guards(self):
        for factor in PHASE_FACTORS:
            pts=timeline(factor)
            base={Fraction(i,50*factor) for i in range(250*factor+1)}
            extras=set(pts)-base
            guards={j*PERIOD+Fraction(2*k,10**6) for j in range(1,6) for k in range(7)}
            self.assertTrue(extras.issubset(guards))
            self.assertLessEqual(len(extras),35)
            self.assertEqual([o for _,_,o in phase_grid(factor) if o is not None],[i/50 for i in range(1,251)])
        self.assertEqual(len(timeline(20))-1,5034)
        with self.assertRaises(ValueError):
            timeline(4000)

    def test_phase_schedule_requires_the_exact_published_fixed_parameter_identity(self):
        rate=SimpleNamespace(name="pulses.HR",unit="Hz",variability="fixed",causality="parameter",start="1.2")
        delay=SimpleNamespace(name="pulses.TD1",unit="s",variability="fixed",causality="parameter",start="0.07")
        validate_parameters([rate,delay])
        for name,value in (("start","1.3"),("causality","input"),("variability","continuous"),("unit","1")):
            edited=copy(rate)
            setattr(edited,name,value)
            with self.assertRaises(ValueError):
                validate_parameters([edited,delay])


if __name__=="__main__":
    unittest.main()
