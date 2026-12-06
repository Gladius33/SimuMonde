"""Portable contract checks. The C++ A/B run is separately opt-in on Linux."""
from copy import deepcopy
from importlib.util import module_from_spec, spec_from_file_location
from pathlib import Path
import tempfile
import unittest

here=Path(__file__).parent
def import_local(name, file):
    spec=spec_from_file_location(name,here/file)
    module=module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


overlay=import_local("pulse_oxygen_overlay","prepare-oxygen-cycle-experiment.py")
audit=import_local("pulse_oxygen_audit","verify-oxygen-cycle-experiment.py")

class OxygenExperimentTests(unittest.TestCase):
    def test_patch_artifact_is_pinned_before_source_copy(self):
        raw=overlay.checked_patch(overlay.PATCH)
        self.assertIn(b"= 55;",raw)
        self.assertIn(b"= 56;",raw)
        with tempfile.TemporaryDirectory() as work:
            modified=Path(work)/"patch"
            modified.write_bytes(raw+b"\n")
            with self.assertRaises(ValueError):
                overlay.checked_patch(modified)

    def test_native_receipt_requires_build_identity_and_closed_private_frame(self):
        lead=b"simumonde-native-fibrosis-capture-frame-v1\t"
        self.assertEqual(audit.frame(lead+b"3\t2\nabc\x00\x01"),(b"abc",b"\x00\x01"))
        for bad in (b"3\t2\nabc\x00",b"3\t2\nabc\x00\x01\x02",b"03\t2\nabc\x00\x01"):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                audit.frame(lead+bad)
        raw=b"simumonde-native-oxygen-cycle-restore-audit-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\t0.3\n"
        audit.header(raw,"simumonde-native-oxygen-cycle-restore-audit-v1","5e29e5b")
        with self.assertRaises(ValueError):
            audit.header(raw,"simumonde-native-oxygen-cycle-restore-audit-v1","")

    def test_future_replay_claim_cannot_be_substituted_for_sampled_evidence(self):
        case={
            "pristine":{"same_process":{"mean-cycle-arterial-o2":{"count":1}},
                        "new_process":{"cardiac-output":{"count":2}},
                        "legacy_in_candidate":{"cardiac-output":{"count":2}}},
            "experimental":{"same_process":{},"new_process":{}},
            "uninterrupted_trace_diff":{}
        }
        receipt={"cases":[case,deepcopy(case)]}
        for item,(profile,_,_,cut,grid) in zip(receipt["cases"],audit.CASES,strict=True):
            for mode in ("pristine","experimental"):
                item[mode].update(profile=profile[0],cut_ms=cut,postcut_pairs=sum(t>=cut for t in grid))
        self.assertTrue(audit.closes_sampled_gap(receipt))
        self.assertFalse(audit.closes_sampled_gap({"cases":[case,deepcopy(case)]}))
        receipt["cases"][1]["experimental"]["new_process"]["cardiac-output"]={"count":1}
        self.assertFalse(audit.closes_sampled_gap(receipt))
        self.assertTrue(audit.delta({0:[0.0]},{0:[-0.0]},1))
        with self.assertRaises(ValueError):
            audit.rows(b"restored\t0\tNaN\n","restored",(0,),1)

    def test_candidate_layout_pins_authorized_exact_identity(self):
        for layout, revision in (("source-export", ""), ("pinned-worktree", "5e29e5b")):
            with self.subTest(layout=layout):
                self.assertEqual(audit.candidate_revision(layout), revision)
                native = f"{audit.RESUME}\tpulse-4.4.0\t4.4.0\t{revision}\t700\t20\t42\n"
                audit.header(native.encode(), audit.RESUME, revision)
                with self.assertRaises(ValueError):
                    audit.header(native.encode(), audit.RESUME, "unexpected")
        for layout in ("", "auto", "5e29e5b0"):
            with self.assertRaises(ValueError):
                audit.candidate_revision(layout)

    def test_fresh_checkpoint_trace_rejects_bad_size_clock_boundary_or_completion(self):
        scope = dict(grid=(0, 500, 700, 1000), onset=500, cut=700, severity="0.3")
        lead = f"{audit.RESUME}\tpulse-4.4.0\t4.4.0\t5e29e5b\t700\t20\t42\n"
        raw = lead + "restored\t700\t0.7\nrestored\t1000\t1\ncomplete\t1000\n"
        audit.check_trace(raw.encode(), audit.RESUME, "5e29e5b", state_size=42, **scope)
        rows = audit.rows(raw.encode(), "restored", (700,1000), 1)
        audit.check_clock(rows, 0.0)
        with self.assertRaises(ValueError):
            audit.check_clock(rows, 0.01)
        for bad in (raw.replace("\t42\n", "\t43\n"),
                    raw.replace("restored\t700", "restored\t680"),
                    raw.replace("complete\t1000", "complete\t980"),
                    raw.replace("complete", "unknown\t1000\ncomplete"),
                    raw.rstrip("\n")):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                audit.check_trace(bad.encode(), audit.RESUME, "5e29e5b", state_size=42, **scope)

    def test_sampled_matrix_gate_never_promotes_legacy_or_forgives_candidate_residuals(self):
        baseline = dict(pristine_difference_observed=True, legacy_difference_observed=True,
                        experimental_matches_same_process_samples=True,
                        experimental_matches_new_process_samples=True,
                        uninterrupted_samples_match_between_builds=True)
        passed = audit.matrix_gate({"cases":[baseline]})
        self.assertTrue(passed["sampled_repair_demonstrated_for_every_case"])
        self.assertEqual(passed["observed_legacy_divergence_cases"], 1)
        self.assertFalse(passed["legacy_exact_replay_supported"])
        self.assertFalse(passed["public_checkpoint_input_allowed"])
        for field in ("pristine_difference_observed", "experimental_matches_new_process_samples",
                      "experimental_matches_same_process_samples", "uninterrupted_samples_match_between_builds"):
            with self.subTest(field=field):
                case = {**baseline, field:False}
                self.assertFalse(audit.matrix_gate({"cases":[case]})["sampled_repair_demonstrated_for_every_case"])

if __name__=="__main__":
    unittest.main()
