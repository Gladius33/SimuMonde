"""Portable cold-plan evidence checks for the one known Modelica fixture."""
import json
from hashlib import sha256
import unittest
from compare_refined_cs import case
from phase_schedule import AUDIT_SCHEMA
from project_trace import SIGNALS


def trace(offset):
    lines=[",".join(["time",*SIGNALS]),*(f"{i/50},{offset},0,101325,101325" for i in range(251))]
    return ("\n".join(lines)+"\n").encode("ascii")


class PhaseEvidence(unittest.TestCase):
    def test_phase_refinement_evidence_requires_opt_in_and_checked_schedule_call_count(self):
        fmu="a"*64
        obs=trace(0.5)
        audit={"schema":AUDIT_SCHEMA,"factor":20,"native_do_step_calls":5034,"output_rows":251,"execution_ns":1,
               "fmu_sha256":fmu,"observations_sha256":sha256(obs).hexdigest(),
               "timing_scope":"one-local-call-not-a-throughput-promise","clinical_validation":False,
               "policy":"known-periodic-boundaries","fixture_timing_parameters_checked":True,"guard_microseconds":2}
        packet=lambda x:json.dumps(x).encode("ascii")
        with self.assertRaisesRegex(ValueError,"phase policy not selected"):
            case(trace(0),obs,packet(audit),fmu)
        observed=case(trace(0),obs,packet(audit),fmu,with_phase=True)
        self.assertEqual(observed["reported_native_calls"],5034)
        self.assertTrue(observed["numerical_regression_accepted"])
        with self.assertRaisesRegex(ValueError,"inconsistent"):
            case(trace(0),obs,packet(audit|{"native_do_step_calls":5000}),fmu,with_phase=True)
        with self.assertRaisesRegex(ValueError,"lacks"):
            case(trace(0),obs,packet(audit|{"fixture_timing_parameters_checked":False}),fmu,with_phase=True)


    def test_phase_summary_matches_base_factor_and_keeps_cost_separate_from_elapsed_time(self):
        import runpy
        from pathlib import Path
        summary=runpy.run_path(str(Path(__file__).with_name("diagnose-phase-cs.py")))["paired_progression"]
        base={"policy":"uniform","factor":20,"numerical_regression_accepted":False,"reported_native_calls":5000}
        fine={"policy":"uniform","factor":4000,"numerical_regression_accepted":True,"reported_native_calls":1000000}
        phase={"policy":"known-periodic-boundaries","factor":20,"numerical_regression_accepted":True,"reported_native_calls":5034}
        out=summary([base,fine,phase])
        self.assertEqual(out["matched_base_factors"],[20])
        self.assertEqual(out["ratio_of_observed_passing_call_counts"],1000000/5034)
        self.assertTrue(out["timing_and_call_counts_are_not_general_throughput_guarantees"])
        self.assertFalse(out["clinical_validation"])
        with self.assertRaisesRegex(ValueError,"matched"):
            summary([fine,phase])


if __name__=="__main__":
    unittest.main()
