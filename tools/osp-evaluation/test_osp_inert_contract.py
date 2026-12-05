"""Portable shape/claim guards; native provider is intentionally absent from CI."""
import json
import math
from pathlib import Path
import tempfile
import unittest

from compare_inert_decay import compare
from private_osp_runtime import archive_libraries
from run_inert_decay import SCHEMA,parse_request,compare as verify_trace


def request(amount,coefficient):
    return json.dumps({"schema":SCHEMA,"initial_amount":amount,"decay_coefficient":coefficient}).encode()


class OspInertContractTests(unittest.TestCase):
    def test_wrong_archive_is_refused_before_any_native_work(self):
        with tempfile.TemporaryDirectory() as work:
            package=Path(work)/"package.tar.gz"
            package.write_bytes(b"not the operator-pinned archive")
            with self.assertRaisesRegex(ValueError,"digest"):
                archive_libraries(package)

    def test_only_agnostic_inert_scalars_pass_request_validation(self):
        self.assertEqual(parse_request(request(7,.25)),(7.0,.25))
        for bad in (request(True,.25),request(7,float("NaN")),request(21,.25),request(7,".25"),
                    request(7,.25).replace(b'"initial_amount"',b'"treatment"')):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                parse_request(bad)

    def test_paired_runs_require_two_distinct_inputs_and_numerical_evidence(self):
        def fake_runner(runtime,fixture,raw):
            a,c=parse_request(raw)
            t=[i*.2 for i in range(21)]
            trace={"times":t,"values":[a*math.exp(-c*x) for x in t]}
            verify_trace(json.dumps(trace).encode(),a,c)
            return trace
        result=compare(None,None,request(7,.25),request(12,1.1),fake_runner)
        self.assertEqual(len(result["alternative_minus_reference"]),21)
        self.assertFalse(result["treatment_modeled"])
        with self.assertRaisesRegex(ValueError,"must differ"):
            compare(None,None,request(7,.25),request(7.,.25),fake_runner)


if __name__=="__main__":
    unittest.main()
