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


def panel():
    subjects = [
        {"label":"juniper","sex_model":"male","age_years":"37","height_m":"1.81","mass_kg":"77"},
        {"label":"sage","sex_model":"female","age_years":"48","height_m":"1.68","mass_kg":"64"},
    ]
    return {"schema":client.PANEL_SCHEMA,"engine":"pulse-4.4.0","subjects":subjects,
            "window_ms":[1000,5000],"control_levels":["0.1","0.23"],
            "sample_ms":[0,1000,3000,5000,10000]}


class LocalJsonPanel(unittest.TestCase):
    def test_panel_json_compilation_preserves_existing_exact_wire_and_subject_order(self):
        expected=(b"simumonde-fictional-study-router-v1\nengine\tpulse-4.4.0\n\n"
                  b"simumonde-fictional-exercise-panel-v1\nengine\tpulse-4.4.0\n"
                  b"subject\tjuniper\tmale\t37\t1.81\t77\nsubject\tsage\tfemale\t48\t1.68\t64\n"
                  b"window-ms\t1000\t5000\nlevel\t0.1\nlevel\t0.23\n"
                  b"sample-ms\t0\nsample-ms\t1000\nsample-ms\t3000\nsample-ms\t5000\nsample-ms\t10000\n")
        doc=panel()
        self.assertEqual(client.compile_request(raw(doc)),expected)
        reordered=dict(reversed(list(doc.items())))
        reordered["subjects"]=[dict(reversed(list(x.items()))) for x in doc["subjects"]]
        self.assertEqual(client.compile_request(raw(reordered)),expected)
        doc["subjects"].reverse()
        self.assertTrue(client.compile_request(raw(doc)).splitlines()[5].startswith(b"subject\tsage"))
        self.assertEqual(client.compile_request(raw(panel()|{"engine":"biogears-8.2.0"})),
                         expected.replace(b"pulse-4.4.0",b"biogears-8.2.0"))

    def test_panel_json_refuses_unknown_inputs_misaligned_clocks_and_invalid_controls(self):
        good=panel()
        for bad in (good|{"treatments":["unsupported"]},good|{"window_ms":[1000,4000]},
                    good|{"sample_ms":[0,1000,3001,5000,10000]},good|{"window_ms":[True,5000]},
                    good|{"control_levels":["0.1","0.10"]},good|{"control_levels":["0","0.3"]},
                    good|{"control_levels":[0.1,"0.23"]},good|{"subjects":[good["subjects"][0]]*2},
                    good|{"subjects":[good["subjects"][0]|{"age_years":"16"},good["subjects"][1]]},
                    good|{"subjects":[good["subjects"][0]|{"diagnosis":"unsupported"},good["subjects"][1]]}):
            with self.subTest(bad=bad), self.assertRaises((ValueError,TypeError)):
                client.compile_request(raw(bad))

    def test_panel_workers_only_reach_pinned_pulse_run_and_receipt_matches_compiled_bytes(self):
        with tempfile.TemporaryDirectory() as work:
            root=Path(work)
            doc=root/"panel.json"
            original=raw(panel())
            doc.write_bytes(original)
            options=dict(action="run",document=doc,document_sha256=client.digest(original),
                         kit=root/"candidate.zip",kit_sha256="b"*64,expect_revision="a"*40,panel_workers=4)
            options.update({name:None for name in client.OPERATORS})
            options["provider_runtime"]=root/"not-used"
            args=SimpleNamespace(**options)
            raw_document,compiled=client.document(args)
            def run(inner):
                self.assertEqual(inner.request.read_bytes(),compiled)
                self.assertTrue(inner.execute and inner.panel_four_workers)
                self.assertFalse(inner.panel_two_workers)
                return dict(selected_engine="pulse-4.4.0",request_sha256=client.digest(compiled),
                            native_executed=True,clinical_validation=False,delivery_authorized=False,state_coupling=False)
            router=SimpleNamespace(run=run,KIT=SimpleNamespace(canonical=lambda x:x))
            with patch.object(client,"load_router",return_value=router):
                result=client.dispatch(args,raw_document,compiled)
            self.assertEqual(result["compiled_request_sha256"],client.digest(compiled))
            self.assertEqual(result["document_sha256"],client.digest(original))
            self.assertFalse(result["receipt"]["clinical_validation"])
            args.action="check"
            with self.assertRaisesRegex(ValueError,"workers require explicit run"):
                client.document(args)
            args.action="run"
            bio=raw(panel()|{"engine":"biogears-8.2.0"})
            doc.write_bytes(bio)
            args.document_sha256=client.digest(bio)
            with self.assertRaisesRegex(ValueError,"require a fictional Pulse panel"):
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


def comparison():
    return {
        "schema":client.COMPARISON_SCHEMA,"engine":"pulse-4.4.0",
        "profile":{"sex_model":"male","age_years":"35","height_m":"1.78","mass_kg":"75"},
        "condition":{"model":"chronic-anemia","normalized_input":"0.15"},"control":"exercise",
        "reference":[{"offset_ms":0,"level":"0"},{"offset_ms":1000,"level":"0.05"}],
        "alternate":[{"offset_ms":0,"level":"0"},{"offset_ms":1000,"level":"0.18"}],
        "sample_ms":[0,200,1000,5000,10000],
    }


class LocalJsonConditionedComparison(unittest.TestCase):
    def test_comparison_matches_native_wire_and_refuses_equivalent_or_unsupported_inputs(self):
        doc=comparison()
        expected=(b"simumonde-fictional-study-router-v1\nengine\tpulse-4.4.0\n\n"
                  b"simumonde-synthetic-conditioned-comparison-v1\nprofile\tmale\t35\t1.78\t75\n"
                  b"condition\tchronic-anemia\t0.15\ncontrol\texercise\n"
                  b"reference\t0\t0\nreference\t1000\t0.05\nalternate\t0\t0\nalternate\t1000\t0.18\n"
                  b"sample\t200\nsample\t1000\nsample\t5000\nsample\t10000\n")
        self.assertEqual(client.compile_request(raw(doc)),expected)
        self.assertEqual(client.compile_request(raw(dict(reversed(list(doc.items()))))),expected)
        equivalent=[{"offset_ms":0,"level":"0.0"},{"offset_ms":200,"level":"0"},
                    {"offset_ms":1000,"level":"0.050"}]
        for changed in (
            {**doc,"engine":"biogears-8.2.0"},
            {**doc,"diagnosis":"unsupported"},
            {**doc,"alternate":equivalent},
            {**doc,"alternate":[{"offset_ms":0,"level":"0"},{"offset_ms":10000,"level":"0.18"}]},
            {**doc,"sample_ms":[0,201,1000,10000]},
        ):
            with self.assertRaises((ValueError,TypeError)):
                client.compile_request(raw(changed))

    def test_comparison_receipt_rejects_resealed_prefix_changes_and_wrong_frontier(self):
        doc=comparison()
        header="simumonde-fictional-study-route-v1\tpulse-4.4.0\tfictional-provider-owned-physiology-only\t"
        proof="simumonde-request-check-v1\tpulse-4.4.0\tconditioned-comparison\tcontract-only\tnot-executed\n"
        dry=header+"contract-only-not-executed\tno-fallback-no-coupling\n"+proof
        head="simumonde-comparison-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\t1000\t5\tobserved-prefix-exact\n"
        result=header+"native-result\tno-fallback-no-coupling\n"+head
        for at in doc["sample_ms"]:
            result+=f"pair\t{at}\t100\t70\t16\t100\t{70 if at<=1000 else 71}\t16\n"
        wrap=lambda s: {"rendered_output":s,"output_sha256":client.digest(s.encode("ascii"))}
        client.check_comparison_output(raw(doc),wrap(dry),False)
        client.check_comparison_output(raw(doc),wrap(result),True)
        for bodies in (
            result.replace("5e29e5b\t1000","5e29e5b\t200"),
            result.replace("pair\t1000\t100\t70\t16\t100\t70","pair\t1000\t100\t70\t16\t100\t71"),
            result.replace("pair\t5000","pair\t5020"),
            result.replace("\t100\t71\t16","\t100\tNaN\t16"),
        ):
            with self.assertRaises(ValueError):
                client.check_comparison_output(raw(doc),wrap(bodies),True)
        with self.assertRaises(ValueError):
            client.check_comparison_output(raw(doc),wrap(dry+"extra\n"),False)


def router_declaration():
    return (b"simumonde-fictional-study-router-catalog-v1\tsimumonde-fictional-study-router-v1\t"
       b"declared-only\tno-model-executed\n"
       b"engine\tpulse-4.4.0\tsimumonde-fictional-experiment-v1\tfictional-provider-owned-physiology-only\t2\n"
       b"engine\tbiogears-8.2.0\tsimumonde-fictional-experiment-v1\tfictional-provider-owned-physiology-only\t2\n"
       b"input-family\tpulse-4.4.0\tsimumonde-fictional-exercise-panel-v1\tfictional-panel-matched-within-profile-only\n"
       b"input-family\tbiogears-8.2.0\tsimumonde-fictional-exercise-panel-v1\tfictional-panel-matched-within-profile-only\n"
       b"input-family\tpulse-4.4.0\tsimumonde-synthetic-conditioned-comparison-v1\tmatched-independent-runs\n"
       b"policy\texplicit-route-only\tno-fallback\tno-implicit-input-or-state-coupling\n")


class LocalJsonSchemaDiscovery(unittest.TestCase):
    def test_discovers_only_explicit_json_schema_provider_intersections(self):
        wire=router_declaration()
        result=client.describe_input_families(wire,client.describe_contract(declaration()))
        families={f["schema"]:f for f in result["families"]}
        self.assertEqual(list(families),[client.SCHEMA,client.PANEL_SCHEMA,client.COMPARISON_SCHEMA])
        self.assertEqual(families[client.COMPARISON_SCHEMA]["providers"],
                         [{"engine":"pulse-4.4.0","local_run_worker_counts":[1]}])
        self.assertEqual(families[client.PANEL_SCHEMA]["providers"],
                         [{"engine":"pulse-4.4.0","local_run_worker_counts":[1,2,4]},
                          {"engine":"biogears-8.2.0","local_run_worker_counts":[1]}])
        self.assertIsNone(result["provider_installed"])
        self.assertFalse(result["native_executed"])
        self.assertFalse(result["provider_fallback"])
        self.assertEqual(result["router_catalogue_sha256"],client.digest(wire))
        changed=wire.replace(b"input-family\tpulse-4.4.0\tsimumonde-synthetic-conditioned-comparison-v1",
                             b"input-family\tbiogears-8.2.0\tsimumonde-synthetic-conditioned-comparison-v1")
        limited=client.describe_input_families(changed,client.describe_contract(declaration()))
        self.assertNotIn(client.COMPARISON_SCHEMA,[f["schema"] for f in limited["families"]])

    def test_schema_discovery_refuses_conflicting_declarations_and_operator_arguments(self):
        wire=router_declaration()
        for bad in (
            wire.replace(b"\tno-fallback\t",b"\tfallback\t"),
            wire.replace(b"input-family\tpulse",b"input-family\tunknown",1),
            wire.replace(b"policy\t",wire.splitlines()[3]+b"\npolicy\t"),
            wire.replace(b"engine\tpulse",b"engine\t../pulse"),
        ):
            with self.assertRaises(ValueError):
                client.describe_input_families(bad,client.describe_contract(declaration()))
        options=dict(action="describe-schemas",document=None,document_sha256=None,model=None,
                     kit=Path("unused"),kit_sha256="b"*64,expect_revision="a"*40)
        options.update({item:None for item in client.OPERATORS})
        args=SimpleNamespace(**options)
        client.inspect_args(args)
        with self.assertRaises(ValueError):
            client.inspect_args(SimpleNamespace(**(options|{"provider_runtime":Path("unused")})))
        with self.assertRaises(ValueError):
            client.inspect_args(SimpleNamespace(**(options|{"model":"some-model"})))


def conditioned_panel():
    case = comparison()
    profile = case.pop("profile")
    case["schema"] = client.CONDITIONED_PANEL_SCHEMA
    case["subjects"] = [{"label": "sage", **profile},
                        {"label": "cedar", **profile, "age_years": "42", "sex_model": "female"}]
    return case


class LocalConditionedPanel(unittest.TestCase):
    def test_conditioned_panel_compiles_distinct_profiles_without_shared_state(self):
        doc = conditioned_panel()
        jobs = client.conditioned_panel_documents(raw(doc))
        self.assertEqual([row[0] for row in jobs], ["cedar", "sage"])
        self.assertIn(b"profile\tfemale\t42\t", jobs[0][2])
        self.assertIn(b"profile\tmale\t35\t", jobs[1][2])
        self.assertEqual(jobs[0][2].splitlines()[5:], jobs[1][2].splitlines()[5:])
        for special in (
            {**doc, "engine": "biogears-8.2.0"},
            {**doc, "control": "medication"},
            {**doc, "subjects": [doc["subjects"][0], {**doc["subjects"][0], "label": "juniper", "age_years": "35.0"}]},
            {**doc, "subjects": [{**doc["subjects"][0], "full_name": "not allowed"}, doc["subjects"][1]]},
        ):
            with self.assertRaises((ValueError,TypeError)):
                client.conditioned_panel_documents(raw(special))

    def test_conditioned_panel_preflights_every_profile_before_any_execution(self):
        options = dict(action="run-conditioned-panel",kit=Path("unused"),kit_sha256="b"*64,
                       expect_revision="a"*40, **{key:None for key in client.OPERATORS})
        actions=[]
        def dispatch(args, body, wire):
            actions.append(args.action)
            if args.action=="check" and b"profile\tmale" in wire:
                raise ValueError("refused by installed provider")
            return b"{}"
        with patch.object(client,"dispatch",side_effect=dispatch):
            with self.assertRaisesRegex(ValueError,"refused"):
                client.dispatch_conditioned_panel(SimpleNamespace(**options),raw(conditioned_panel()))
        self.assertEqual(actions,["check","check"])


class FictionalTimingJson(unittest.TestCase):
    def timing(self):
        return {"schema":client.TIMING_SCHEMA,"engine":"pulse-4.4.0",
                "profile":{"sex_model":"female","age_years":"43","height_m":"1.68","mass_kg":"65"},
                "initial_shape":["0.1","0.08","0.06"],"perturbed_shape":["0.35","0.22","0.18"],
                "event_ms":1000,"selection_start_ms":2000,"withdrawal_ms":[4000,6000],
                "sample_ms":[0,1000,2000,4000,6000,10000]}

    def test_timing_json_compiles_only_one_whole_fictional_profile_and_two_observed_boundaries(self):
        doc=self.timing()
        wire=client.compile_request(raw(doc))
        self.assertEqual(wire,client.compile_request(raw(dict(reversed(list(doc.items()))))))
        self.assertEqual(wire,
            b"simumonde-fictional-study-router-v1\nengine\tpulse-4.4.0\n\n"
            b"simumonde-fictional-copd-timing-pair-v1\nprofile\tfemale\t43\t1.68\t65\n"
            b"initial-shape\t0.1\t0.08\t0.06\nexacerbation\t1000\t0.35\t0.22\t0.18\n"
            b"withdrawal-pair\t2000\t4000\t6000\nsample\t0\nsample\t1000\nsample\t2000\n"
            b"sample\t4000\nsample\t6000\nsample\t10000\n")
        for changed in ({"dose":"1"},{"engine":"biogears-8.2.0"},{"withdrawal_ms":[6000,4000]},
                        {"withdrawal_ms":[4000,6500]},{"withdrawal_ms":[4000,True]},
                        {"initial_shape":["0.1","0.08","-0.00"]},{"perturbed_shape":doc["initial_shape"]},
                        {"sample_ms":[0,1000,2000,4000,6000]}):
            with self.subTest(changed=changed), self.assertRaises(ValueError):
                client.compile_request(raw({**doc,**changed}))

    def panel(self):
        doc=self.timing()
        first=doc.pop("profile")
        return {**doc,"schema":client.TIMING_PANEL_SCHEMA,"subjects":[
            {"label":"alpha",**first},
            {"label":"beta","sex_model":"male","age_years":"39","height_m":"1.76","mass_kg":"72"},
        ]}

    def test_timing_panel_json_matches_the_existing_native_route_and_refuses_duplicate_profiles(self):
        doc=self.panel()
        fixture=Path(__file__).resolve().parents[2]/"fixtures/p01/fictional-native-timing-panel.tsv"
        self.assertEqual(client.compile_request(raw(doc)),fixture.read_bytes())
        self.assertEqual(client.compile_request(raw(dict(reversed(list(doc.items()))))),fixture.read_bytes())
        for changed in (
            {**doc,"patient_id":"123"},
            {**doc,"engine":"biogears-8.2.0"},
            {**doc,"withdrawal_ms":[4000,6100]},
            {**doc,"subjects":[doc["subjects"][0]]},
            {**doc,"subjects":[doc["subjects"][0],{**doc["subjects"][0],"label":"other","age_years":"43.0"}]},
            {**doc,"subjects":[doc["subjects"][0],{**doc["subjects"][1],"label":"alpha"}]},
        ):
            with self.subTest(changed=changed), self.assertRaises(ValueError):
                client.compile_request(raw(changed))

    def test_timing_panel_receipt_binds_each_profile_and_rejects_rehashed_corruption(self):
        doc=raw(self.panel())
        route=("simumonde-fictional-study-route-v1\tpulse-4.4.0\tdeclared\t"
               "native-result\tno-fallback-no-coupling\n")
        body=("simumonde-api-fictional-copd-timing-panel-v1\tpulse-4.4.0\t4.4.0\t20\t4000\t6000\t6\tno-ranking\tclinical-use-unsupported\n"
              "columns\tsubject\tpreset\toffset-ms\tobservation-phase\toxygen-fraction-late-minus-early\n")
        for label in ("alpha","beta"):
            for arm in ("pulse-default-virtual-support-v1","pulse-alternate-virtual-support-v1"):
                body+=f"contrast\t{label}\t{arm}\t6000\tearly-withdrawn-only\t0.125\n"
                body+=f"contrast\t{label}\t{arm}\t10000\tboth-withdrawn\t-0.125\n"
        def check(output,executed=True):
            client.check_timing_panel_output(doc,{"rendered_output":output,
                "output_sha256":client.digest(output.encode("ascii"))},executed)
        good=route+body
        check(good)
        pre=route.replace("native-result","contract-only-not-executed")
        pre+="simumonde-fictional-copd-timing-panel-preflight-v1\tpulse-4.4.0\t2\t4000\t6000\t6\tno-model-executed\n"
        check(pre,False)
        for bad in (good.replace("contrast\tbeta","contrast\talpha"),
                    good.replace("6000\tearly-withdrawn-only","6000\tboth-withdrawn"),
                    good.replace("4.4.0\t20\t4000","4.4.0\t17\t4000"),
                    good.replace("0.125","1.1"),
                    good.rsplit("\n",2)[0]+"\n"):
            with self.subTest(bad=bad[-200:]),self.assertRaises(ValueError):
                check(bad)

    def test_timing_trajectory_json_requires_all_observations_and_reproduces_each_contrast(self):
        doc=self.panel()
        base=client.compile_request(raw(doc))
        doc["schema"]=client.TIMING_TRAJECTORY_SCHEMA
        self.assertEqual(client.compile_request(raw(doc)),base.replace(
            client.TIMING_PANEL_WIRE.encode("ascii"),client.TIMING_TRAJECTORY_WIRE.encode("ascii"),1))
        route=("simumonde-fictional-study-route-v1\tpulse-4.4.0\tdeclared\t"
               "native-result\tno-fallback-no-coupling\n")
        body=("simumonde-api-fictional-copd-timing-panel-trajectory-v2\tpulse-4.4.0\t4.4.0\t20"
              "\t4000\t6000\t6\tno-ranking\tclinical-use-unsupported\n"
              "columns\tsubject\tpreset\toffset-ms\tobservation-phase\toxygen-fraction-late-minus-early\n")
        arms=("pulse-default-virtual-support-v1","pulse-alternate-virtual-support-v1")
        for label in ("alpha","beta"):
            for arm in arms:
                body+=f"contrast\t{label}\t{arm}\t6000\tearly-withdrawn-only\t0.125\n"
                body+=f"contrast\t{label}\t{arm}\t10000\tboth-withdrawn\t0.125\n"
        body+=("columns\tsubject\tpreset\tschedule\toffset-ms\tnative-clock-s\tmodeled-selection"
               "\theart-per-min\tbreaths-per-min\ttidal-volume-ml"
               "\texpiratory-resistance-cmH2O.s/L\toxygen-saturation-fraction\n")
        for label in ("alpha","beta"):
            for arm in ("no-support",*arms):
                for at in doc["sample_ms"]:
                    for schedule,end in (("early",4000),("late",6000)):
                        selected=arm if 2000<at<=end else "no-support"
                        sat="0.875" if arm in arms and schedule=="late" and at>4000 else "0.75"
                        body+=f"sample\t{label}\t{arm}\t{schedule}\t{at}\t{at//1000}\t{selected}\t70\t15\t500\t1\t{sat}\n"
        def check(output,executed=True):
            client.check_timing_panel_output(raw(doc),{"rendered_output":output,
                "output_sha256":client.digest(output.encode("ascii"))},executed)
        good=route+body
        check(good)
        pre=route.replace("native-result","contract-only-not-executed")
        check(pre+"simumonde-fictional-copd-timing-panel-trajectory-preflight-v2\tpulse-4.4.0\t2\t4000\t6000\t6\tno-model-executed\n",False)
        for bad in (good.replace("0.125","0.25",1),good.replace("0.875","0.75",1),
                    good.replace("500\t1","NaN\t1",1),good.replace("\t6000\t6\t","\t6000\t8\t",1),
                    good.replace("early\t0\t0\tno-support","late\t0\t0\tno-support",1),
                    good.rsplit("\n",2)[0]+"\n"):
            with self.subTest(bad=bad[-200:]),self.assertRaises(ValueError):
                check(bad)

    def test_timing_receipt_rejects_rehashed_wrong_boundary_phase_or_incomplete_rows(self):
        doc=raw(self.timing())
        route=("simumonde-fictional-study-route-v1\tpulse-4.4.0\tdeclared\t"
               "native-result\tno-fallback-no-coupling\n")
        body=("simumonde-api-fictional-copd-timing-pair-v1\tpulse-4.4.0\t4000\t6000\t6\tno-ranking\tclinical-use-unsupported\n"
              "columns\tpreset\toffset-ms\tobservation-phase\toxygen-fraction-late-minus-early\n")
        for arm in ("pulse-default-virtual-support-v1","pulse-alternate-virtual-support-v1"):
            body+=f"contrast\t{arm}\t6000\tearly-withdrawn-only\t0.125\n"
            body+=f"contrast\t{arm}\t10000\tboth-withdrawn\t-0.125\n"
        def check(output,executed=True):
            client.check_timing_output(doc,{"rendered_output":output,
                "output_sha256":client.digest(output.encode("ascii"))},executed)
        good=route+body
        check(good)
        pre=route.replace("native-result","contract-only-not-executed")
        pre+="simumonde-fictional-copd-timing-preflight-v1\tpulse-4.4.0\t4000\t6000\t6\tno-model-executed\n"
        check(pre,False)
        for bad in (good.replace("6000\tearly-withdrawn-only","6000\tboth-withdrawn"),
                    good.replace("6000\t6\tno-ranking","7000\t6\tno-ranking"),
                    good.replace("0.125","NaN"),good.replace("0.125","1.1"),
                    good.rsplit("\n",2)[0]+"\n"):
            with self.subTest(bad=bad[-200:]),self.assertRaises(ValueError):
                check(bad)


def batch_document():
    a=scenario()
    b=deepcopy(a)
    b["profile"]["age_years"]="52"
    return {"schema":client.BATCH_SCHEMA,"engine":a["engine"],"cases":[
        {"label":"juniper","experiment":a},{"label":"sage","experiment":b},
    ]}


class FictionalBatch(unittest.TestCase):
    def test_batch_compiles_independent_profiles_and_binds_each_request(self):
        doc=batch_document()
        engine,rows=client.batch_jobs(raw(doc))
        self.assertEqual(engine,"pulse-4.4.0")
        manifest=json.loads(client.compile_batch(raw(doc)))
        self.assertEqual([x["label"] for x in manifest["cases"]],["juniper","sage"])
        self.assertFalse(manifest["native_executed"])
        for row,(_,body,wire,_) in zip(manifest["cases"],rows,strict=True):
            self.assertEqual(row["request_sha256"],client.digest(wire))
            self.assertEqual(row["input_sha256"],client.digest(body))
        self.assertNotEqual(*[row["request_sha256"] for row in manifest["cases"]])

    def test_batch_preflight_binds_all_cases_to_one_installed_runtime(self):
        args=SimpleNamespace(kit=Path("fixture"),kit_sha256="b"*64,expect_revision="a"*40)
        doc=batch_document()
        calls=[]
        def fixture_dispatch(inner,body,wire):
            calls.append(inner.action)
            output="simumonde-fictional-study-route-v1\tpulse-4.4.0\tprobe\tcontract-only-not-executed\tno-fallback-no-coupling\n"
            receipt=dict(revision=inner.expect_revision,kit_sha256=inner.kit_sha256,
                         runtime_sha256="c"*64,program_sha256="d"*64,
                         rendered_output=output,output_sha256=client.digest(output.encode()),
                         selected_engine="pulse-4.4.0",provider_identity=None)
            if args.kit==Path("wrong") and len(calls)%2==0:
                receipt["program_sha256"]="e"*64
            return client.canonical_batch({"receipt":receipt})
        with patch.object(client,"dispatch",side_effect=fixture_dispatch):
            plan=client.preflight_batch(args,raw(doc))
            self.assertEqual(calls,["check","check"])
            self.assertFalse(plan["native_executed"])
            self.assertEqual(plan["installation"]["program_sha256"],"d"*64)
            self.assertEqual(len(plan["cases"]),2)
            args.kit=Path("wrong")
            with self.assertRaisesRegex(ValueError,"one exact installed runtime"):
                client.preflight_batch(args,raw(doc))

    def test_batch_launches_only_after_the_complete_exact_preflight(self):
        args=SimpleNamespace(kit=Path("fixture"),kit_sha256="b"*64,expect_revision="a"*40,
                             expect_batch_plan_sha256="0"*64)
        args.__dict__.update({k:None for k in client.OPERATORS})
        authored=raw(batch_document())
        calls=[]
        altered=False
        invalid_second=False
        def fake(inner,body,wire):
            calls.append(inner.action)
            profile=json.loads(body)["profile"]["age_years"]
            if invalid_second and profile=="52" and inner.action=="check":
                raise ValueError("second route not supported")
            native=inner.action=="run"
            phase="native-result" if native else "contract-only-not-executed"
            output=f"simumonde-fictional-study-route-v1\tpulse-4.4.0\tprobe\t{phase}\tno-fallback-no-coupling\n"
            receipt=dict(revision=inner.expect_revision,kit_sha256=inner.kit_sha256,
                         runtime_sha256="c"*64,program_sha256="d"*64,
                         rendered_output=output,output_sha256=client.digest(output.encode()),
                         selected_engine="pulse-4.4.0",
                         provider_identity={"entrypoint":"other" if altered and profile=="52" else "one"}
                             if native else None)
            return client.canonical_batch({"receipt":receipt})
        with patch.object(client,"dispatch",side_effect=fake):
            with self.assertRaisesRegex(ValueError,"reviewed installed preflight"):
                client.execute_batch(args,authored)
            self.assertEqual(calls,["check","check"])
            calls.clear()
            args.expect_batch_plan_sha256=client.digest(client.canonical_batch(client.preflight_batch(args,authored)))
            calls.clear()
            invalid_second=True
            with self.assertRaisesRegex(ValueError,"second route not supported"):
                client.execute_batch(args,authored)
            self.assertEqual(calls,["check","check"])
            calls.clear()
            invalid_second=False
            result=json.loads(client.execute_batch(args,authored))
            self.assertEqual(calls,["check","check","run","run"])
            self.assertTrue(result["native_executed"])
            self.assertFalse(result["clinical_validation"])
            calls.clear()
            altered=True
            with self.assertRaisesRegex(ValueError,"different native provider identities"):
                client.execute_batch(args,authored)
            self.assertEqual(calls,["check","check","run","run"])

    def test_batch_refuses_mixed_providers_and_duplicate_effective_cases(self):
        mutations=(
            lambda doc:doc["cases"][1]["experiment"].update(engine="biogears-8.2.0"),
            lambda doc:doc["cases"][1]["experiment"]["profile"].update(age_years="43.0"),
            lambda doc:doc["cases"][1]["experiment"].update(patient_name="not accepted"),
            lambda doc:doc["cases"][1].update(label=doc["cases"][0]["label"]),
        )
        for alter in mutations:
            doc=batch_document()
            alter(doc)
            with self.assertRaises((ValueError,TypeError)):
                client.batch_jobs(raw(doc))


def batch_receipt_fixture():
    document=raw(batch_document())
    engine,jobs=client.batch_jobs(document)
    installed={"revision":"a"*40,"kit_sha256":"b"*64,"runtime_sha256":"c"*64,"program_sha256":"d"*64}
    flags={"state_coupling":False,"clinical_validation":False,"delivery_authorized":False}
    base={"document_sha256":client.digest(document),"engine":engine,"installation":installed,**flags}
    scope="fictional-provider-owned-physiology-only"
    rows,proof=[],[]
    for label,request,compiled,model in jobs:
        common={"label":label,"model":model,"route":scope,
                "input_sha256":client.digest(request),"request_sha256":client.digest(compiled)}
        output=f"simumonde-fictional-study-route-v1\t{engine}\t{scope}\tnative-result\tno-fallback-no-coupling\nfictional\t{label}\n"
        rows.append(common|{"receipt":installed|flags|{
            "schema":"simumonde-local-study-kit-receipt-v2","selected_engine":engine,"native_executed":True,
            "provider_identity":{"scope":"entrypoint-and-explicit-assets-not-transitive-runtime",
                                 "entrypoint_sha256":"e"*64,"technical_asset_manifest_sha256":"f"*64},
            "includes_vendor_assets":False,"request_sha256":common["request_sha256"],
            "rendered_output":output,"output_sha256":client.digest(output.encode("ascii")),
        }})
        proof.append(common|{"preflight_output_sha256":"0"*64})
    review=client.canonical_batch(base|{"schema":client.BATCH_PLAN,"native_executed":False,"cases":proof})
    return document,review,base|{"schema":"simumonde-fictional-experiment-batch-result-v1",
                                 "native_executed":True,"review_sha256":client.digest(review),"cases":rows}


class BatchReceiptAudit(unittest.TestCase):
    def test_batch_audit_checks_order_pinned_routes_and_provider_identity(self):
        document,review,result=batch_receipt_fixture()
        report=client.audit_batch_receipts(document,review,client.canonical_batch(result))
        self.assertTrue(report["bytes_match_review"])
        self.assertFalse(report["authenticity_established"])
        self.assertFalse(report["executed_by_auditor"])
        self.assertFalse(report["clinical_validation"])
        for alter in (
            lambda r:r["cases"].reverse(),
            lambda r:r["cases"][1]["receipt"]["provider_identity"].update(entrypoint_sha256="7"*64),
            lambda r:r["cases"][1]["receipt"].update(request_sha256=r["cases"][0]["request_sha256"]),
            lambda r:r["cases"][0]["receipt"].update(rendered_output="changed\n"),
            lambda r:r.update(clinical_validation=True),
        ):
            changed=deepcopy(result)
            alter(changed)
            with self.assertRaises((ValueError,TypeError)):
                client.audit_batch_receipts(document,review,client.canonical_batch(changed))

    def test_batch_repeat_preserves_case_differences_and_does_not_infer_independence(self):
        document,review,first=batch_receipt_fixture()
        left=client.canonical_batch(first)
        same=client.compare_batch_receipts(document,review,left,left)
        self.assertTrue(same["exact_output_match"] and same["same_record_bytes"])
        self.assertFalse(same["independent_execution_established"])
        second=deepcopy(first)
        case=second["cases"][1]["receipt"]
        case["rendered_output"]+="different-fictional-observation\n"
        case["output_sha256"]=client.digest(case["rendered_output"].encode("ascii"))
        changed=client.compare_batch_receipts(document,review,left,client.canonical_batch(second))
        self.assertFalse(changed["exact_output_match"])
        self.assertEqual([x["exact_output_match"] for x in changed["cases"]],[True,False])
        for r in second["cases"]:
            r["receipt"]["provider_identity"]["entrypoint_sha256"]="6"*64
        with self.assertRaisesRegex(ValueError,"different provider identities"):
            client.compare_batch_receipts(document,review,left,client.canonical_batch(second))

    def test_batch_audit_cli_checks_independent_pins_and_never_uses_a_provider(self):
        import subprocess
        import sys
        document,review,first=batch_receipt_fixture()
        with tempfile.TemporaryDirectory() as work:
            folder=Path(work)
            files=[folder/key for key in ("document.json","plan.json","left.json","right.json")]
            def write(path,body):
                path.write_bytes(body)
                return client.digest(body)
            pins=[write(p,b) for p,b in zip(files[:3],(document,review,client.canonical_batch(first)),strict=True)]
            args=[files[0],"--document-sha256",pins[0],"--batch-plan",files[1],"--batch-plan-sha256",pins[1],
                  "--batch-receipt",files[2],"--batch-receipt-sha256",pins[2]]
            def call(mode,*extra):
                return subprocess.run([sys.executable,"-B",SCRIPT,mode,*args,*extra],
                                      capture_output=True,check=False,timeout=10)
            checked=call("audit-batch")
            self.assertEqual(checked.returncode,0,checked.stderr)
            self.assertTrue(json.loads(checked.stdout)["bytes_match_review"])
            denied=call("audit-batch","--provider-runtime",folder/"unusable")
            self.assertEqual((denied.returncode,denied.stdout),(2,b""))
            files[2].write_bytes(files[2].read_bytes()+b" ")
            denied=call("audit-batch")
            self.assertEqual((denied.returncode,denied.stdout),(2,b""))
            write(files[2],client.canonical_batch(first))
            second=deepcopy(first)
            r=second["cases"][1]["receipt"]
            r["rendered_output"]+="different-fictional-observation\n"
            r["output_sha256"]=client.digest(r["rendered_output"].encode("ascii"))
            pin=write(files[3],client.canonical_batch(second))
            diff=call("compare-batch","--batch-repeat",files[3],"--batch-repeat-sha256",pin)
            self.assertEqual(diff.returncode,1,diff.stderr)
            self.assertFalse(json.loads(diff.stdout)["exact_output_match"])
