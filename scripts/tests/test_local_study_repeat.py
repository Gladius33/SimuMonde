"""Portable comparison conformance. All test records are synthetic."""
from copy import deepcopy
import importlib.util
from pathlib import Path
import unittest

spec=importlib.util.spec_from_file_location("_repeat_check",Path(__file__).resolve().parents[1]/"compare-local-study-receipts.py")
repeat=importlib.util.module_from_spec(spec)
spec.loader.exec_module(repeat)


def sample():
    engine="pulse-4.4.0"
    out=f"simumonde-fictional-study-route-v1\t{engine}\tfictional-provider-owned-physiology-only\tnative-result\tno-fallback-no-coupling\nillustrative\n"
    return {"schema":"simumonde-local-study-kit-receipt-v2","revision":"a"*40, "selected_engine":engine,
            "native_executed":True,
            "provider_identity":{"scope":"entrypoint-and-explicit-assets-not-transitive-runtime",
                                 "entrypoint_sha256":"b"*64,"technical_asset_manifest_sha256":"c"*64},
            "rendered_output":out, "output_sha256":repeat.sha(out.encode("ascii")),
            **{field:"d"*64 for field in ("kit_sha256","runtime_sha256","program_sha256","request_sha256")},
            **{flag:False for flag in repeat.FLAGS}}


class RepeatReceiptTests(unittest.TestCase):
    def test_exact_repeat_does_not_attest_independence_or_checkpoint_restore(self):
        raw=repeat.canonical(sample())
        witness=repeat.compare(raw,raw)
        self.assertTrue(witness["exact_output_match"])
        self.assertTrue(witness["same_record_bytes"])
        self.assertFalse(witness["independent_execution_established"])
        self.assertFalse(witness["authenticity_established"])
        self.assertFalse(witness["native_state_restoration_tested"])
        self.assertFalse(witness["clinical_validation"])

    def test_repeat_reports_output_difference_and_rejects_mislabeled_inputs(self):
        a,b=sample(),sample()
        b["rendered_output"]=a["rendered_output"].replace("illustrative","different")
        raw=repeat.canonical(a)
        with self.assertRaisesRegex(ValueError,"outputs do not match"):
            repeat.compare(raw,repeat.canonical(b))
        b["output_sha256"]=repeat.sha(b["rendered_output"].encode("ascii"))
        self.assertFalse(repeat.compare(raw,repeat.canonical(b))["exact_output_match"])
        for key in ("request_sha256","kit_sha256","program_sha256"):
            changed=deepcopy(b)
            changed[key]="e"*64
            with self.assertRaisesRegex(ValueError,key):
                repeat.compare(raw,repeat.canonical(changed))
        b["provider_identity"]["entrypoint_sha256"]="f"*64
        with self.assertRaisesRegex(ValueError,"provider_identity"):
            repeat.compare(raw,repeat.canonical(b))

    def test_repeat_refuses_preflight_records_extra_fields_and_wrong_model_header(self):
        a=sample()
        for key,value in (("clinical_validation",True),("native_executed",False),
                          ("arbitrary_path","not allowed"),("schema","simumonde-local-study-kit-receipt-v1")):
            b=dict(a,**{key:value})
            with self.assertRaises(ValueError):
                repeat.checked(repeat.canonical(b))
        b={**a,"rendered_output":a["rendered_output"].replace("pulse-4.4.0","biogears-8.2.0")}
        b["output_sha256"]=repeat.sha(b["rendered_output"].encode("ascii"))
        with self.assertRaisesRegex(ValueError,"selected native result"):
            repeat.checked(repeat.canonical(b))
        with self.assertRaisesRegex(ValueError,"noncanonical"):
            repeat.checked(repeat.canonical(a)+b"\n")

    def test_repeat_binds_the_pinned_biogears_sdk_and_rejects_mixed_provenance(self):
        a=sample()
        a["selected_engine"]="biogears-8.2.0"
        a["rendered_output"]=a["rendered_output"].replace("pulse-4.4.0",a["selected_engine"])
        a["output_sha256"]=repeat.sha(a["rendered_output"].encode("ascii"))
        a["provider_identity"]={
            "scope":"entrypoint-and-pinned-sdk-objects-not-host-runtime",
            "entrypoint_sha256":"b"*64,
            "biogears_libraries_sha256":repeat.biogears_libraries_sha256(),
        }
        raw=repeat.canonical(a)
        self.assertTrue(repeat.compare(raw,raw)["exact_output_match"])
        bad=deepcopy(a)
        bad["provider_identity"]["biogears_libraries_sha256"]="0"*64
        with self.assertRaisesRegex(ValueError,"unknown pinned BioGears"):
            repeat.checked(repeat.canonical(bad))
        legacy=deepcopy(a)
        legacy["provider_identity"]["scope"]="entrypoint-and-explicit-assets-not-transitive-runtime"
        legacy["provider_identity"].pop("biogears_libraries_sha256")
        self.assertEqual(repeat.checked(repeat.canonical(legacy)),legacy)
        with self.assertRaisesRegex(ValueError,"provider_identity"):
            repeat.compare(raw,repeat.canonical(legacy))
