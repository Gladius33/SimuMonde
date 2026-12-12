"""Portable readout checks; records are fictional and no provider is invoked."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from test_reproduce_local_study_receipt import MATCH, record, repro, structured_fixture
import test_local_experiment_json as timing_cases

VIEW = repro.load("_local_panel_readout_test", "read-local-panel-views.py")


def fixture():
    body, wire, native, wrapper = structured_fixture()
    doc = json.loads(body)
    lines = [native["rendered_output"].splitlines()[0],
             VIEW.SCHEMA + "\tpulse-4.4.0\t4.4.0\t20\tboundary-observed-before-control",
             "controls\t1000\t5000\t0.1\t0.23",
             "\t".join(VIEW.COLUMNS)]
    for k, subject in enumerate(doc["subjects"]):
        lines.append("case\t" + subject["label"])
        for t in doc["sample_ms"]:
            values = [70+k,16,90,71+k,16,90,73+k,17,88,1,0,0,3,1,-2]
            lines.append("\t".join(map(str, ["sample", t, 80+t//1000, *values])))
    lines.append("complete\t2\t5\twithin-profile-only-no-clinical-inference")
    return body, wrapper, "\n".join(lines)+"\n"


def receipt(wrapper, output):
    return MATCH.canonical({**wrapper,"receipt":{
        **wrapper["receipt"],"rendered_output":output,"output_sha256":MATCH.sha(output.encode("ascii"))}})


def timing_fixture():
    doc=timing_cases.FictionalTimingJson().panel()
    doc["schema"]=timing_cases.client.TIMING_TRAJECTORY_SCHEMA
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

    authored=MATCH.canonical(doc)
    request_hash=MATCH.sha(timing_cases.client.compile_request(authored))
    wrapper={"schema":"simumonde-fictional-experiment-json-result-v1","action":"run",
             "document_sha256":MATCH.sha(authored),"compiled_request_sha256":request_hash,
             "receipt":{**record(),"request_sha256":request_hash}}
    return authored,wrapper,route+body



class PanelReadout(unittest.TestCase):
    def test_exact_pins_project_fictional_panel_without_provider_or_profile_leakage(self):
        doc, wrapper, output = fixture()
        captured = receipt(wrapper, output)
        a = VIEW.readout(doc,MATCH.sha(doc),captured,MATCH.sha(captured))
        self.assertEqual(a,VIEW.readout(doc,MATCH.sha(doc),captured,MATCH.sha(captured)))
        report = json.loads(a)
        self.assertEqual(report["native_output_sha256"],MATCH.sha(output.encode("ascii")))
        self.assertFalse(report["native_executed_by_readout"])
        self.assertFalse(report["clinical_validation"])
        self.assertFalse(report["receipt_authenticity_established"])
        observation = report["observations"]
        self.assertEqual(observation["units"],{"hr":"1/min","rr":"1/min","map":"mmHg"})
        first, second = observation["subjects"]
        self.assertEqual([first["label"],second["label"]],["juniper","sage"])
        self.assertEqual([r["offset_ms"] for r in second["samples"]],[0,1000,3000,5000,10000])
        self.assertEqual(second["samples"][2]["high-delta"],{"hr":"3","rr":"1","map":"-2"})
        self.assertNotIn(b"age_years",a)

    def test_refuses_repinned_wrong_grid_units_cases_deltas_and_unclosed_result(self):
        doc, wrapper, output = fixture()
        for changed in (
            output.replace("sample\t3000","sample\t3100",1),
            output.replace("case\tjuniper","case\tsage",1),
            output.replace("high-map:mmHg","high-map:kPa",1),
            output.replace("\t3\t1\t-2","\t3\t2\t-2",1),
            output.replace("\t70\t16\t90","\tNaN\t16\t90",1),
            output.replace("1000\t5000\t0.1","1000\t5000\t0.11",1),
            output.replace("sample\t3000\t83","sample\t3000\t80",1),
            output.rsplit("\n",2)[0]+"\n",
            output+"late-row\n",
        ):
            captured=receipt(wrapper,changed)
            with self.subTest(changed_hash=MATCH.sha(captured)), self.assertRaises(ValueError):
                VIEW.readout(doc,MATCH.sha(doc),captured,MATCH.sha(captured))

    def test_timing_readout_preserves_same_event_grid_and_refuses_repinned_contrast(self):
        doc, wrapper, output = timing_fixture()
        captured = receipt(wrapper, output)
        blob = VIEW.readout(doc,MATCH.sha(doc),captured,MATCH.sha(captured))
        result = json.loads(blob)
        self.assertEqual(result["schema"], "simumonde-fictional-copd-timing-trajectory-readout-v1")
        self.assertFalse(result["native_executed_by_readout"])
        self.assertFalse(result["receipt_authenticity_established"])
        self.assertFalse(result["clinical_validation"])
        self.assertNotIn(b"age_years",blob)
        obs=result["observations"]
        self.assertEqual((len(obs["samples"]),len(obs["contrasts"])),(72,8))
        self.assertEqual(obs["withdrawal_ms"],[4000,6000])
        self.assertEqual(obs["samples"][0]["schedule"],"early")
        self.assertEqual(obs["samples"][1]["schedule"],"late")
        self.assertEqual(obs["samples"][0]["oxygen_saturation_fraction"],"0.75")
        self.assertEqual(obs["contrasts"][0]["oxygen_fraction_late_minus_early"],"0.125")
        for changed in (output.replace("0.125","0.25",1),output.rsplit("\n",2)[0]+"\n"):
            bad=receipt(wrapper,changed)
            with self.assertRaises(ValueError):
                VIEW.readout(doc,MATCH.sha(doc),bad,MATCH.sha(bad))

    def test_cli_mismatched_pin_refuses_without_partial_output(self):
        doc, wrapper, output = fixture()
        captured = receipt(wrapper, output)
        with tempfile.TemporaryDirectory() as root:
            a,b = Path(root)/"document.json",Path(root)/"receipt.json"
            a.write_bytes(doc)
            b.write_bytes(captured)
            call = [sys.executable,"-B",VIEW.__file__,str(a),"--document-sha256",MATCH.sha(doc),
                    "--receipt",str(b),"--receipt-sha256",MATCH.sha(captured)]
            good = subprocess.run(call,capture_output=True,check=True)
            self.assertEqual(good.stdout,VIEW.readout(doc,MATCH.sha(doc),captured,MATCH.sha(captured)))
            self.assertFalse(good.stderr)
            bad = subprocess.run([*call[:-1],"0"*64],capture_output=True,check=False)
            self.assertEqual(bad.returncode,2)
            self.assertFalse(bad.stdout)
            self.assertEqual(b.read_bytes(),captured)
            self.assertEqual(a.read_bytes(),doc)
