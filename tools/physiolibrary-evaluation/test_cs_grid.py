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


    def test_native_cs_refinement_does_not_infer_fine_step_calls_from_the_output_grid(self):
        import json
        from hashlib import sha256
        from compare_refined_cs import AUDIT_SCHEMA, case
        from project_trace import SIGNALS
        fmu="a"*64
        def content(offset):
            return ("\n".join([",".join(["time",*SIGNALS]),
                   *(f"{i/50},{offset},0,101325,101325" for i in range(251))])+"\n").encode("ascii")
        direct=content(0)
        obs=content(2)
        def record(raw,**changes):
            return json.dumps({"schema":AUDIT_SCHEMA,"factor":400,"native_do_step_calls":100000,"output_rows":251,
                "execution_ns":1,"fmu_sha256":fmu,"observations_sha256":sha256(raw).hexdigest(),
                "timing_scope":"one-local-call-not-a-throughput-promise","clinical_validation":False}|changes).encode("ascii")
        result=case(direct,obs,record(obs),fmu)
        self.assertFalse(result["numerical_regression_accepted"])
        self.assertEqual(result["observed_grid_points"],251)
        with self.assertRaisesRegex(ValueError,"inconsistent"):
            case(direct,obs,record(obs,native_do_step_calls=251),fmu)
        with self.assertRaisesRegex(ValueError,"exact fixed grid"):
            shortened=obs.replace(b"0.22,2",b"0.221,2")
            case(direct,shortened,record(shortened),fmu)
        self.assertTrue(case(direct,content(0.5),record(content(0.5)),fmu)["numerical_regression_accepted"])


    def test_refinement_summary_reports_first_observed_passing_factor_only(self):
        diagnose=runpy.run_path(str(Path(__file__).with_name("diagnose-refined-cs.py")))["progression"]
        bad={"factor":2000,"numerical_regression_accepted":False}
        good={"factor":4000,"numerical_regression_accepted":True}
        report=diagnose([good,bad])
        self.assertEqual(report["smallest_passing_observed_factor"],4000)
        self.assertTrue(report["tested_cost_is_not_a_throughput_promise"])
        self.assertFalse(report["clinical_validation"])
        with self.assertRaisesRegex(ValueError,"duplicate"):
            diagnose([bad,bad])


if __name__=="__main__":
    unittest.main()
