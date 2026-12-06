"""Portable clock partition tests; no FMI or vendor file is imported."""
import runpy
from pathlib import Path
import unittest

api=runpy.run_path(str(Path(__file__).with_name("sample-cs-grid.py")))
grid=api["grid"]


class CsClock(unittest.TestCase):
    def test_native_cs_refinement_keeps_fixed_observation_clock_without_accumulated_drift(self):
        for factor in api["FACTORS"]:
            rows=list(grid(factor))
            self.assertEqual(len(rows),250*factor)
            self.assertEqual(rows[0][0],0.)
            self.assertTrue(all(step>0 for _,step,_ in rows))
            self.assertEqual([out for _,_,out in rows if out is not None],[i/50 for i in range(1,251)])
            self.assertEqual(rows[-1][2],5.)
        with self.assertRaises(ValueError):
            list(grid(100000))


if __name__=="__main__":
    unittest.main()
