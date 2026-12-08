"""Portable readout checks; records are fictional and no provider is invoked."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from test_reproduce_local_study_receipt import MATCH, repro, structured_fixture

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
