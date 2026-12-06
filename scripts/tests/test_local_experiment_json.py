"""Portable structured-input conformance; no native provider is executed."""
from copy import deepcopy
import importlib.util
import json
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch


SCRIPT=Path(__file__).resolve().parents[1]/"local-experiment-json.py"
spec=importlib.util.spec_from_file_location("_p01_json_request_test",SCRIPT)
client=importlib.util.module_from_spec(spec)
spec.loader.exec_module(client)


def scenario():
    return {"schema":client.SCHEMA,"engine":"pulse-4.4.0","model":"copd-vertical-proof-v1",
            "profile":{"sex_model":"female","age_years":"43","height_m":"1.68","mass_kg":"65"},
            "parameters":{"checkpoint-ms":"10000","at-ms":"1000","initial-bronchitis":"0.1"},
            "sample_ms":[0,1000,10000,30000]}


def raw(doc):
    return json.dumps(doc).encode("ascii")


class LocalJsonContract(unittest.TestCase):
    def test_local_json_compiles_order_independent_document_to_exact_router_bytes(self):
        value=scenario()
        expected=(b"simumonde-fictional-study-router-v1\nengine\tpulse-4.4.0\n\n"
           b"simumonde-fictional-experiment-v1\nprofile\tfemale\t43\t1.68\t65\n"
           b"model\tcopd-vertical-proof-v1\nparameter\tat-ms\t1000\n"
           b"parameter\tcheckpoint-ms\t10000\nparameter\tinitial-bronchitis\t0.1\n"
           b"sample-ms\t0\nsample-ms\t1000\nsample-ms\t10000\nsample-ms\t30000\n")
        self.assertEqual(client.compile_request(raw(value)),expected)
        reordered=dict(reversed(list(value.items())))
        reordered["parameters"]=dict(reversed(list(value["parameters"].items())))
        self.assertEqual(client.compile_request(raw(reordered)),expected)
        alternate={**scenario(),"engine":"biogears-8.2.0","model":"quiet-respiratory-grid-v1",
                   "parameters":{},"sample_ms":[0,20,2000],"posture":"unspecified"}
        self.assertIn(b"posture\tunspecified\nsample-ms\t0\n",client.compile_request(raw(alternate)))

    def test_local_json_refuses_invalid_numbers_duplicates_and_non_neutral_fields(self):
        doc=scenario()
        for bad in [raw({**doc,"engine":"any"}),
                    raw({**doc,"patient_name":"not accepted"}),
                    raw({**doc,"sample_ms":[0,True,1000]}),
                    raw({**doc,"sample_ms":[0,1000,1000]}),
                    raw({**doc,"model":"bad\nmodel"}),
                    raw({**doc,"parameters":{"x":"-0.0"}}),
                    raw({**doc,"parameters":{"x":1.0}}),
                    raw({**doc,"parameters":{"x":float("nan")}}),
                    raw({**doc,"observe":["one","one"]}),
                    raw(doc).replace(b'"age_years": "43"',b'"age_years": "43","age_years": "44"'),
                    b" "*16385]:
            with self.subTest(bad=bad[:100]), self.assertRaises((ValueError,TypeError)):
                client.compile_request(bad)

    def test_local_json_preflight_binds_document_and_refuses_native_arguments(self):
        with tempfile.TemporaryDirectory() as d:
            folder=Path(d)
            f=folder/"doc.json"
            authored=raw(scenario())
            f.write_bytes(authored)
            opts=dict(action="check",document=f,kit=folder/"kit.zip",kit_sha256="b"*64,
                      expect_revision="a"*40,document_sha256=client.digest(authored))
            opts.update({item:None for item in client.OPERATORS})
            args=SimpleNamespace(**opts)
            actual,compiled=client.document(args)
            self.assertEqual(actual,authored)
            self.assertEqual(compiled,client.compile_request(authored))
            args.provider_runtime=folder/"unused"
            with self.assertRaisesRegex(ValueError,"check cannot accept native"):
                client.document(args)
            args.provider_runtime=None
            f.write_bytes(authored+b" ")
            with self.assertRaisesRegex(ValueError,"expected digest"):
                client.document(args)


def declaration():
    return (b"simumonde-fictional-experiment-contract-v1\tsimumonde-fictional-experiment-v1\t"
       b"declaration-only\tinstallation-unchecked\tclinical-use-unsupported\n"
       b"envelope\tascii-tsv-lf\t4096\t12\t3\t16\n"
       b"order\tprofile\tmodel\tparameter-rows\tsample-ms-rows\n"
       b"sample-grid\tunsigned-ms\tstarts-at-zero\tstrictly-increasing\tmodel-specific-limits\n"
       b"model\tcardio-renal-pulmonary-v1\tsimumonde-synthetic-cardio-renal-pulmonary-v1\t1\n"
       b"required-parameter\tcardio-renal-pulmonary-v1\tsome-shape\tfinite-text-number\tmodel-specific-bounds\n"
       b"observation-projection\tcardio-renal-pulmonary-v1\tobserve-rows-after-parameters-before-samples\n"
       b"available-observation\tcardio-renal-pulmonary-v1\tcardiac-output\tL/min\n")


class LocalJsonDiscovery(unittest.TestCase):
    def test_local_json_catalog_reads_model_contract_without_inferring_provider_availability(self):
        raw=declaration()
        result=client.describe_contract(raw,"cardio-renal-pulmonary-v1")
        self.assertIsNone(result["provider_installed"])
        self.assertFalse(result["native_executed"])
        self.assertFalse(result["clinical_validation"])
        self.assertEqual(result["source_wire_sha256"],client.digest(raw))
        entry=result["models"][0]
        self.assertEqual(entry["required_parameters"],["some-shape"])
        self.assertEqual(entry["observable_units"],{"cardiac-output":"L/min"})
        self.assertEqual(entry["provider_declarations"],[])

    def test_local_json_catalog_refuses_malformed_declarations_and_operator_paths(self):
        raw=declaration()
        for bad in (raw.replace(b"pulmonary-v1\t1\n",b"pulmonary-v1\t2\n"),
                    raw+b"unknown\tcardio-renal-pulmonary-v1\tno\n",
                    raw.replace(b"declaration-only",b"native-executed"),
                    raw.replace(b"cardiac-output\tL/min",b"cardiac-output\t../untrusted")):
            with self.assertRaises(ValueError):
                client.describe_contract(bad,"cardio-renal-pulmonary-v1")
        opts=dict(action="describe",document=None,document_sha256=None,model=None,
                  kit=Path("unused"),kit_sha256="b"*64,expect_revision="a"*40)
        opts.update({item:None for item in client.OPERATORS})
        a=SimpleNamespace(**opts)
        client.inspect_args(a)
        a.provider_runtime=Path("unused")
        with self.assertRaisesRegex(ValueError,"no document or provider paths"):
            client.inspect_args(a)
