"""Conformance of the offline observation verifier; no provider is loaded."""
import importlib.util
from pathlib import Path
import tempfile
import unittest
import sys
import subprocess


SCRIPT=Path(__file__).resolve().parents[1]/"audit-p01-local-replay.py"
spec=importlib.util.spec_from_file_location("_p01_replay_audit_test",SCRIPT)
audit=importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)
rec=audit.RECEIPT


def record(mutate=lambda x:x):
    lines=[
        "simumonde-fictional-study-route-v1\tpulse-4.4.0\tfictional-provider-owned-physiology-only\tnative-result\tno-fallback-no-coupling",
        "simumonde-api-copd-vertical-proof-v1\tpulse-4.4.0\t5e29e5b\t1000\t2000\t20\tclinical-use-unsupported",
        "checkpoint\t100\tnative-memory-only\tno-state-export",
        "comparison\t2\tsame-provider-separated","replay-observed\ttrue\tfalse",
        "max-absolute-gap\t0.125\t0\t0\t0",
        "columns\t"+"\t".join(audit.CHANNELS[1:]),
    ]
    for arm,values in (("reference",[70,70,70,70]),("event-continuous",[70,70,74,75]),
                       ("event-restored",[None,None,74,75.125])):
        lines.extend(f"observation\t{arm}\t{i*1000}\t{i}\t{h}\t12\t500\t9" for i,h in enumerate(values) if h is not None)
    output=mutate("\n".join(lines)+"\n")
    return rec.canonical({"schema":"simumonde-local-study-kit-receipt-v2","revision":"a"*40,
        "selected_engine":"pulse-4.4.0","native_executed":True,
        "provider_identity":{"scope":"entrypoint-and-explicit-assets-not-transitive-runtime",
            "entrypoint_sha256":"b"*64,"technical_asset_manifest_sha256":"c"*64},
        "rendered_output":output,"output_sha256":rec.sha(output.encode("ascii")),
        **{field:"d"*64 for field in ("kit_sha256","runtime_sha256","program_sha256","request_sha256")},
        **{flag:False for flag in rec.FLAGS}})


class LocalReplayAudit(unittest.TestCase):
    def test_p01_replay_rederives_grid_and_first_difference(self):
        raw=record()
        report=audit.read_trace(raw,rec.sha(raw))
        self.assertEqual(report["comparison_grid_ms"],[2000,3000])
        self.assertEqual(report["channels"][audit.CHANNELS[1]],{
            "first_observed_difference_ms":3000,"max_absolute_gap":0.125})
        self.assertTrue(all(report[key] is False for key in ("observer_executed_provider",
            "native_state_identity_attested","authenticity_established","clinical_validation")))

    def test_p01_replay_rejects_rehashed_false_gap_and_invalid_grid(self):
        pairs=(("gap\t0.125","gap\t0.25"),("restored\t3000","restored\t2000"),
               ("replay-observed\ttrue\tfalse","replay-observed\ttrue\ttrue"),
               ("event-continuous\t1000\t1\t70","event-continuous\t1000\t1\t71"),
               ("restored\t3000\t3\t75.125","restored\t3000\t3\tNaN"))
        for old,new in pairs:
            raw=record(lambda text: text.replace(old,new))
            with self.subTest(new=new), self.assertRaises(ValueError):
                audit.read_trace(raw,rec.sha(raw))

    def test_p01_replay_budget_is_caller_pinned_and_failure_is_machine_visible(self):
        raw=record()
        limits=dict.fromkeys(audit.CHANNELS,0)
        limits[audit.CHANNELS[1]]=0.124
        budget=rec.canonical({"schema":"simumonde-operator-numerical-replay-budget-v1","limits":limits})
        with tempfile.TemporaryDirectory() as d:
            receipt=Path(d)/"receipt.json"
            budget_file=Path(d)/"budget.json"
            receipt.write_bytes(raw)
            budget_file.write_bytes(budget)
            base=[sys.executable,"-B",SCRIPT,receipt,"--receipt-sha256",rec.sha(raw)]
            q=subprocess.run([*base,"--budget",budget_file,"--budget-sha256",rec.sha(budget)],capture_output=True,check=False)
            self.assertEqual(q.returncode,1)
            self.assertIn(b'"operator_observation_limits_met":false',q.stdout)
            self.assertFalse(q.stderr)
            q=subprocess.run([*base,"--budget",budget_file,"--budget-sha256","0"*64],capture_output=True,check=False)
            self.assertEqual((q.returncode,q.stdout),(2,b""))
            passed=audit.apply_budget(audit.read_trace(raw,rec.sha(raw)),budget,rec.sha(budget))
            self.assertFalse(passed["operator_observation_limits_met"])

    def test_p01_phased_replay_audits_event_boundary_and_refuses_shifted_clock(self):
        def phased(text, phase="at-event-before-action"):
            return text.replace("simumonde-api-copd-vertical-proof-v1",
                                "simumonde-api-copd-phased-vertical-proof-v1").replace(
               "\t1000\t2000\t20\tclinical-use-unsupported",
               f"\t1000\t1000\t20\t{phase}\tclinical-use-unsupported").replace(
               "observation\tevent-restored\t2000",
               "observation\tevent-restored\t1000\t1\t70\t12\t500\t9\n"
               "observation\tevent-restored\t2000")
        raw=record(phased)
        report=audit.read_trace(raw,rec.sha(raw))
        self.assertEqual(report["checkpoint_phase"],"at-event-before-action")
        self.assertEqual(report["comparison_grid_ms"],[1000,2000,3000])
        self.assertFalse(report["native_state_identity_attested"])
        for bad in (record(lambda x: phased(x,"after-event")),
                    record(lambda x: phased(x).replace("event-restored\t2000\t2",
                                                       "event-restored\t2000\t2.0001"))):
            with self.assertRaises(ValueError):
                audit.read_trace(bad,rec.sha(bad))
