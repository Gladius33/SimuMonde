#!/usr/bin/env python3
"""The three-arm fictional window receipt must be complete and causal."""
import contextlib
import io
import runpy
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from receipt_traces import COPD_WINDOW_ARMS, COPD_WINDOW_COLUMNS
from study_inputs import COPD_WINDOW_RESULT, NativeWindowRefusal, study_result_schema

STUDY = runpy.run_path(str(Path(__file__).with_name("p01-study.py")))
IDENTITY = {"rust_api_sha256": "1"*64, "pulse_probe_sha256": "2"*64,
            "technical_manifest_sha256": "3"*64}
GRID = (0, 1000, 2000, 3000, 4000, 5000, 6000)
REQUEST = (
    b"simumonde-fictional-experiment-v1\nprofile\tfemale\t43\t1.68\t65\n"
    b"model\tcopd-support-window-v1\nparameter\tinitial-bronchitis\t0.10\n"
    b"parameter\tinitial-left\t0.08\nparameter\tinitial-right\t0.06\n"
    b"parameter\tat-ms\t1000\nparameter\tevent-bronchitis\t0.35\n"
    b"parameter\tevent-left\t0.22\nparameter\tevent-right\t0.18\n"
    b"parameter\tsupport-ms\t2000\nparameter\twithdrawal-ms\t4000\n"
) + b"".join(f"sample-ms\t{t}\n".encode() for t in GRID)


def result():
    rows = [COPD_WINDOW_RESULT+b"\tpulse-4.4.0\t5e29e5b\t1000\t2000\t4000\t20\t"
            b"observed-before-actions\tno-ranking\tclinical-use-unsupported",
            b"\t".join((b"columns", *COPD_WINDOW_COLUMNS))]
    for i, arm in enumerate(COPD_WINDOW_ARMS):
        witness = b"selection-observed-start-and-withdrawal" if i else b"no-support-window"
        rows.append(b"\t".join((b"branch", arm, witness)))
        for t in GRID:
            selected = arm if 2000 < t <= 4000 else COPD_WINDOW_ARMS[0]
            hr = (80+i if t > 2000 else 80)
            rows.append(b"\t".join((b"observation",arm,str(t).encode(),str(t/1000).encode(),
                                    str(hr).encode(),b"12",b"400",b"2",b"0.96",selected)))
    return b"\n".join((*rows,b""))


def pack(request, trace):
    return STUDY["canonical"](STUDY["receipt"](request, trace, IDENTITY))


class CopdWindowReceipt(unittest.TestCase):
    def test_support_window_verifies_all_arms_without_assuming_recovery(self):
        raw = result()
        self.assertIn(b"\t6000\t6.0\t82\t12\t400\t2\t0.96\tno-support\n",raw)
        found, request, trace = STUDY["decode_receipt"](pack(REQUEST,raw))
        self.assertEqual((request,trace,found["identity"]), (REQUEST,raw,IDENTITY))
        self.assertEqual(study_result_schema(request), COPD_WINDOW_RESULT)

    def test_support_window_rejects_bad_authored_boundaries_and_profiles(self):
        for old,new in ((b"withdrawal-ms\t4000",b"withdrawal-ms\t6000"),
                        (b"support-ms\t2000",b"support-ms\t2100"),
                        (b"sample-ms\t4000\n",b""),
                        (b"initial-right\t0.06",b"initial-left\t0.06"),
                        (b"initial-right\t0.06",b"initial-right\t-0"),
                        (b"initial-right\t0.06",b"initial-right\t0.3"),
                        (b"event-left\t0.22",b"flow-L-per-min\t0.22"),
                        (b"female\t43",b"female\t17"),
                        (b"initial-right\t0.06",b"initial-right\tNaN")):
            with self.subTest(new=new), self.assertRaises(ValueError):
                study_result_schema(REQUEST.replace(old,new,1))

    def test_support_window_refuses_rehashed_semantic_mutations(self):
        raw = result()
        arm = COPD_WINDOW_ARMS[2]
        row = b"observation\t"+arm+b"\t4000\t4.0\t82\t12\t400\t2\t0.96\t"+arm
        before = b"observation\t"+arm+b"\t2000\t2.0\t80\t12\t400\t2\t0.96\tno-support"
        after = b"observation\t"+arm+b"\t5000\t5.0\t82\t12\t400\t2\t0.96\tno-support"
        for old,new in ((row,row[:-(len(arm))]+b"no-support"),
                        (after,after[:-len(b"no-support")]+arm),
                        (before,before.replace(b"\t80\t",b"\t81\t")),
                        (row,row.replace(b"\t4.0\t",b"\t4.001\t")),
                        (row,row.replace(b"\t0.96\t",b"\t1.1\t")),
                        (row,row.replace(b"\t82\t",b"\tnan\t")),
                        (row+b"\n",b""),
                        (b"\tno-ranking\t",b"\ttreatment-ranking\t"),
                        (b"observed-before-actions",b"native-checkpoint-restored"),
                        (b"\t1000\t2000\t4000\t",b"\t1000\t2000\t5000\t"),
                        (b"branch\t"+arm,b"branch\t"+COPD_WINDOW_ARMS[1])):
            altered = raw.replace(old,new,1)
            self.assertNotEqual(altered,raw)
            with self.subTest(new=new), self.assertRaises(ValueError):
                STUDY["decode_receipt"](pack(REQUEST,altered))

    def test_support_window_refusal_neither_creates_nor_replaces_a_receipt(self):
        def run(action, target, recipe):
            cmd = ["p01-study", action, str(target),
                   "--rust","rust","--pulse","pulse","--data","data",
                   "--rust-sha",IDENTITY["rust_api_sha256"],
                   "--pulse-sha",IDENTITY["pulse_probe_sha256"],
                   "--manifest-sha",IDENTITY["technical_manifest_sha256"]]
            if action=="capture":
                cmd.extend(("--request",str(recipe)))
            out,err=io.StringIO(),io.StringIO()
            refused=NativeWindowRefusal("native-window-deadline", "native support-window deadline exceeded")
            def fail(*args):
                raise refused
            with patch.object(sys,"argv",cmd), patch.dict(STUDY["main"].__globals__,run_study=fail), \
                    contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
                self.assertEqual(STUDY["main"](),2)
            self.assertEqual(out.getvalue(),"")
            self.assertEqual(err.getvalue(),"study refused: native support-window deadline exceeded\n")

        with TemporaryDirectory() as work:
            folder=Path(work)
            request,target=folder/"recipe.tsv",folder/"receipt.json"
            request.write_bytes(REQUEST)
            run("capture",target,request)
            self.assertFalse(target.exists())
            stored=pack(REQUEST,result())
            target.write_bytes(stored)
            run("replay",target,request)
            self.assertEqual(target.read_bytes(),stored)


if __name__ == "__main__":
    unittest.main()
