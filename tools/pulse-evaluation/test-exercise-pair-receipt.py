"""Portable checks of independent model exercise receipts, no native dependency."""
import importlib.util
import json
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

from exercise_pair_contract import BOUNDARY, REFERENCE, check_pair, check_ready, plan
from quiet_pair_contract import PAIR, PROVIDERS, READY

spec = importlib.util.spec_from_file_location("_exercise_pair_cli_test",
                                              Path(__file__).with_name("p01-exercise-pair.py"))
exercise = importlib.util.module_from_spec(spec)
spec.loader.exec_module(exercise)
tool = exercise.driver
GRID = (0,1000,2000,3500,5000)
REQUEST = (b"simumonde-fictional-experiment-v1\nprofile\tfemale\t38\t1.68\t62\nmodel\tshared-exercise-v1\n"
           b"parameter\texercise-level\t0.2\nparameter\tonset-ms\t1000\nparameter\twithdrawal-ms\t3500\n"
           + b"".join(f"sample-ms\t{t}\n".encode() for t in GRID))


def split(header, bodies):
    return header+b"\n"+b"".join(b"provider\t"+key+b"\t"+str(len(body)).encode()+b"\n"+body
                             for key,body in zip(PROVIDERS,bodies,strict=True))


def trace(provider, revision, offsets, increase, start_clock=0.0):
    h = (b"simumonde-api-exercise-model-course-v1\t"+provider+b"\t"+revision+b"\t1000\t3500\t0.2\t20\t5\t"+
         BOUNDARY+b"\tclinical-use-unsupported\n"+REFERENCE+b"\n")
    deltas=b"".join(f"model-difference\t{t}\t{d}\t0\t0\n".encode() for t,d in zip(offsets,increase,strict=True))
    arms=b"".join(f"observation\t{name}\t{t}\t{start_clock+t/1000}\t{72+d}\t13\t88\n".encode()
                  for name,data in (("reference",[0]*len(offsets)),("exercise",increase))
                  for t,d in zip(offsets,data,strict=True))
    return h+deltas+arms


def args(action, folder, **extra):
    native = dict.fromkeys(tool.NATIVE)
    if action != "verify":
        native = dict.fromkeys(native,Path("not accessed in unit checks"))
        native.update(rust_sha256="a"*64,pulse_sha256="b"*64,biogears_sha256="c"*64,manifest_sha256="d"*64)
    return SimpleNamespace(**(dict(action=action,request=None,receipt=folder/"receipt.json",receipt_sha256=None)
                              | native | extra))


class ExercisePair(unittest.TestCase):
    def fixtures(self):
        return (trace(PROVIDERS[0],b"5e29e5b",GRID,(0,0,1,1,2),100.0),
                trace(PROVIDERS[1],b"4195c28b",GRID,(0,0,2,2,0),0.0))

    def test_exercise_pair_rejects_bad_delta_clock_and_effect_before_action(self):
        p,b=self.fixtures()
        good=check_pair(REQUEST,split(PAIR,(p,b)))
        self.assertEqual(good["sample_pairs"],5)
        self.assertEqual(good["within_provider_nonzero_samples"],{"pulse-4.4.0":3,"biogears-8.2.0":2})
        for payload in (
            split(PAIR,(b,p)),
            split(PAIR,(p,b.replace(b"model-difference\t2000\t2",b"model-difference\t2000\t1"))),
            split(PAIR,(trace(PROVIDERS[0],b"5e29e5b",GRID,(0,1,1,1,2)),b)),
            split(PAIR,(p,b.replace(b"exercise\t2000\t2.0",b"exercise\t2000\t2.2"))),
            split(PAIR,(p,b.replace(b"within-provider-reference",b"combined-fitted-reference"))),
        ):
            with self.assertRaises(ValueError):
                check_pair(REQUEST,payload)

    def test_exercise_requires_explicit_normalized_window_and_both_ready_providers(self):
        self.assertEqual(plan(REQUEST),(GRID,1000,3500,0.2))
        for bad in (REQUEST.replace(b"exercise-level",b"physical-watts"),
                    REQUEST.replace(b"withdrawal-ms\t3500",b"withdrawal-ms\t3700"),
                    REQUEST.replace(b"exercise-level\t0.2",b"exercise-level\t0"),
                    REQUEST.replace(b"onset-ms",b"withdrawal-ms")):
            with self.assertRaises(ValueError):
                plan(bad)
        ready=tuple(b"simumonde-native-study-readiness-v1\t"+p+
                    b"\texercise-model-course\texercise-course\tnative-contract-verified\tno-model-executed\n"
                    for p in PROVIDERS)
        check_ready(split(READY,ready))
        with self.assertRaises(ValueError):
            check_ready(split(READY,(ready[0],ready[1].replace(b"contract-verified",b"driver-unavailable"))))

    def test_exercise_receipt_is_not_quiet_receipt_and_dry_verification_has_no_model_run(self):
        paired=split(PAIR,self.fixtures())
        with tempfile.TemporaryDirectory() as work:
            folder=Path(work); request=folder/"plan.tsv"; receipt=folder/"receipt.json"
            request.write_bytes(REQUEST)
            with patch.object(tool,"run_pair",return_value=paired) as operator:
                cap=json.loads(tool.run(args("capture",folder,request=request),exercise.EXERCISE))
                raw=receipt.read_bytes(); pin=cap["receipt_sha256"]
                self.assertEqual(operator.call_count,1)
                self.assertEqual(json.loads(raw)["schema"],exercise.EXERCISE.schema)
                with self.assertRaises(ValueError):
                    tool.verified(raw,pin)
                dry=json.loads(tool.run(args("verify",folder,receipt_sha256=pin),exercise.EXERCISE))
                self.assertFalse(dry["native_executed"])
                self.assertEqual(operator.call_count,1)
                again=json.loads(tool.run(args("recompute",folder,receipt_sha256=pin),exercise.EXERCISE))
                self.assertTrue(again["native_executed"])
                self.assertEqual(again["within_provider_nonzero_samples"],dry["within_provider_nonzero_samples"])
                self.assertEqual(receipt.read_bytes(),raw)


if __name__=="__main__":
    unittest.main()
