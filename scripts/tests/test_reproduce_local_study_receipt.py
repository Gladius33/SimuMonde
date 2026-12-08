"""Contract checks use synthetic local records and never start a provider."""
from copy import deepcopy
import importlib.util
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch


SCRIPT=Path(__file__).resolve().parents[1]/"reproduce-local-study-receipt.py"
spec=importlib.util.spec_from_file_location("_p01_reproduce_test",SCRIPT)
repro=importlib.util.module_from_spec(spec)
spec.loader.exec_module(repro)
MATCH=repro.MATCH
REQUEST=b"simumonde-fictional-study-router-v1\nengine\tpulse-4.4.0\n\nfixture\n"


def record():
    out="simumonde-fictional-study-route-v1\tpulse-4.4.0\tfictional-provider-owned-physiology-only\tnative-result\tno-fallback-no-coupling\nobservation\tfixture\n"
    return {"schema":"simumonde-local-study-kit-receipt-v2","revision":"a"*40,"selected_engine":"pulse-4.4.0",
      "native_executed":True,
      "provider_identity":{"scope":"entrypoint-and-explicit-assets-not-transitive-runtime",
                           "entrypoint_sha256":"b"*64,"technical_asset_manifest_sha256":"c"*64},
      "rendered_output":out,"output_sha256":MATCH.sha(out.encode("ascii")),
      "kit_sha256":"d"*64,"runtime_sha256":"d"*64,"program_sha256":"d"*64,
      "request_sha256":MATCH.sha(REQUEST),**{flag:False for flag in MATCH.FLAGS}}


def arguments(folder, action):
    receipt=folder/"receipt.json"
    rq=folder/"authored.tsv"
    raw=MATCH.canonical(record())
    receipt.write_bytes(raw)
    rq.write_bytes(REQUEST)
    return SimpleNamespace(action=action,receipt=receipt,receipt_sha256=MATCH.sha(raw),
        request=rq,kit=folder/"private.zip",kit_sha256="d"*64,expect_revision="a"*40,
        provider_runtime=None,provider_data=None,provider_runtime_sha256=None,
        provider_data_sha256=None,biogears_libdir=None)


class LocalReproduce(unittest.TestCase):
    def test_local_reproduction_kit_contains_the_extracted_runner_dependencies(self):
        names=set(repro.RUN.KIT.helper_paths(False,with_router=True))
        self.assertTrue({"scripts/p01-offline-kit.py","scripts/install-p01-api-runtime.py",
                         "scripts/reproduce-local-study-receipt.py","scripts/run-local-study-kit.py",
                         "scripts/compare-local-study-receipts.py"} <= names)

    def test_local_reproduction_binds_previous_receipt_and_source_request(self):
        r=record()
        raw=MATCH.canonical(r)
        self.assertEqual(repro.checked_recipe(raw,MATCH.sha(raw),REQUEST,r["kit_sha256"],r["revision"]),r)
        for args in ((raw,"0"*64,REQUEST,r["kit_sha256"],r["revision"]),
                     (raw,MATCH.sha(raw),REQUEST+b"wrong",r["kit_sha256"],r["revision"]),
                     (raw,MATCH.sha(raw),REQUEST,"0"*64,r["revision"]),
                     (raw,MATCH.sha(raw),REQUEST,r["kit_sha256"],"b"*40)):
            with self.assertRaises(ValueError):
                repro.checked_recipe(*args)

    def test_local_reproduction_refuses_data_and_preflight_mismatches_before_native(self):
        with tempfile.TemporaryDirectory() as d:
            folder=Path(d)
            a=arguments(folder,"fresh")
            a.provider_runtime=folder/"probe"
            a.provider_runtime_sha256="b"*64
            a.provider_data=folder/"data"
            a.provider_data_sha256="e"*64
            with patch.object(repro.RUN,"run") as worker:
                with self.assertRaisesRegex(ValueError,"data manifest"):
                    repro.reproduce(a)
                worker.assert_not_called()
            a.provider_data_sha256="c"*64
            dry={**record(),"native_executed":False,"provider_identity":None,"program_sha256":"f"*64}
            with patch.object(repro.RUN,"run",return_value=dry) as worker:
                with self.assertRaisesRegex(ValueError,"installed preflight"):
                    repro.reproduce(a)
                worker.assert_called_once()
                self.assertFalse(worker.call_args.args[0].execute)

    def test_local_reproduction_distinguishes_check_fresh_and_changed_observations(self):
        with tempfile.TemporaryDirectory() as d:
            folder=Path(d)
            a=arguments(folder,"check")
            dry={**record(),"native_executed":False,"provider_identity":None}
            emitted=deepcopy(record())
            emitted["rendered_output"]=emitted["rendered_output"].replace("fixture","different")
            emitted["output_sha256"]=MATCH.sha(emitted["rendered_output"].encode("ascii"))
            with patch.object(repro.RUN,"run",return_value=dry) as worker:
                r=repro.reproduce(a)
                self.assertFalse(r["fresh_provider_executed"])
                self.assertNotIn("exact_observation_match",r)
                self.assertIsNone(worker.call_args.args[0].provider_runtime)
            a.action="fresh"
            a.provider_runtime=folder/"probe"
            a.provider_runtime_sha256="b"*64
            a.provider_data=folder/"data"
            a.provider_data_sha256="c"*64
            with patch.object(repro.RUN,"run",side_effect=[dry,emitted]) as worker:
                r=repro.reproduce(a)
                self.assertTrue(r["fresh_provider_executed"])
                self.assertFalse(r["exact_observation_match"])
                self.assertFalse(r["native_state_restored"])
                self.assertFalse(r["prior_execution_authenticated"])
                a,b=(call.args[0] for call in worker.call_args_list)
                self.assertEqual(a.request,b.request)
                self.assertNotEqual(a.request,folder/"authored.tsv")
                self.assertTrue(b.execute)


class PulsePanelReplay(unittest.TestCase):
    def test_explicit_workers_and_cross_check_require_a_matching_pulse_panel(self):
        with tempfile.TemporaryDirectory() as d:
            folder=Path(d)
            a=arguments(folder,"fresh")
            a.provider_runtime=folder/"probe"
            a.provider_runtime_sha256="b"*64
            a.provider_data=folder/"data"
            a.provider_data_sha256="c"*64
            row="simumonde-fictional-exercise-panel-preflight-v1\tpulse-4.4.0\t2\t2\t5\tno-model-executed"
            header=record()["rendered_output"].splitlines()[0].replace("native-result","contract-only-not-executed")
            dry={**record(),"native_executed":False,"provider_identity":None,
                 "rendered_output":header+"\n"+row+"\n"}
            a.panel_replay="workers"
            with patch.object(repro.RUN,"run",side_effect=[dry,record()]) as worker:
                r=repro.reproduce(a)
                self.assertTrue(r["exact_observation_match"])
                self.assertEqual(r["panel_replay"],"workers")
                preflight,current=[x.args[0] for x in worker.call_args_list]
                self.assertFalse(preflight.panel_two_workers)
                self.assertTrue(current.panel_two_workers)
            a.panel_replay="cross-check"
            with patch.object(repro.RUN,"run",side_effect=[dry,record(),record()]) as worker:
                r=repro.reproduce(a)
                self.assertTrue(r["serial_matches_two_workers"])
                self.assertTrue(r["exact_observation_match"])
                self.assertFalse(r["clinical_validation"])
                self.assertEqual([x.args[0].panel_two_workers for x in worker.call_args_list],[False,False,True])
            changed=deepcopy(record())
            changed["rendered_output"]=changed["rendered_output"].replace("fixture","different")
            changed["output_sha256"]=MATCH.sha(changed["rendered_output"].encode("ascii"))
            with patch.object(repro.RUN,"run",side_effect=[dry,record(),changed]):
                r=repro.reproduce(a)
                self.assertFalse(r["serial_matches_two_workers"])
                self.assertFalse(r["exact_observation_match"])
            for malformed in (row.replace("no-model-executed","native-result"),
                              row.replace("\t5\t","\t17\t"),row+"\textra"):
                bad={**dry,"rendered_output":header+"\n"+malformed+"\n"}
                with patch.object(repro.RUN,"run",return_value=bad) as worker:
                    with self.assertRaisesRegex(ValueError,"Pulse exercise panel"):
                        repro.reproduce(a)
                    worker.assert_called_once()
            a.action="check"
            with patch.object(repro.RUN,"run") as worker:
                with self.assertRaisesRegex(ValueError,"explicit fresh"):
                    repro.reproduce(a)
                worker.assert_not_called()


    def test_four_worker_replay_comparison_keeps_serial_and_four_modes_distinct(self):
        with tempfile.TemporaryDirectory() as d:
            folder=Path(d)
            a=arguments(folder,"fresh")
            a.provider_runtime=folder/"probe"
            a.provider_runtime_sha256="b"*64
            a.provider_data=folder/"data"
            a.provider_data_sha256="c"*64
            line="simumonde-fictional-exercise-panel-preflight-v1\tpulse-4.4.0\t2\t2\t5\tno-model-executed"
            header=record()["rendered_output"].splitlines()[0].replace("native-result","contract-only-not-executed")
            dry={**record(),"native_executed":False,"provider_identity":None,"rendered_output":header+"\n"+line+"\n"}
            a.panel_replay="four-workers"
            with patch.object(repro.RUN,"run",side_effect=[dry,record()]) as worker:
                r=repro.reproduce(a)
                self.assertTrue(r["exact_observation_match"])
                self.assertFalse(worker.call_args_list[0].args[0].panel_four_workers)
                self.assertTrue(worker.call_args_list[1].args[0].panel_four_workers)
            a.panel_replay="cross-check-four"
            with patch.object(repro.RUN,"run",side_effect=[dry,record(),record()]) as worker:
                r=repro.reproduce(a)
                self.assertTrue(r["serial_matches_four_workers"])
                self.assertTrue(r["exact_observation_match"])
                self.assertEqual([x.args[0].panel_four_workers for x in worker.call_args_list],[False,False,True])
                self.assertTrue(all(not x.args[0].panel_two_workers for x in worker.call_args_list))
                self.assertFalse(r["clinical_validation"])
