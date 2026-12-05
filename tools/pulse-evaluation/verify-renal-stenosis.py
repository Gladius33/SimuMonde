#!/usr/bin/env python3
"""Check fictional vendor stenosis initialization through both Rust transports."""
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
from pathlib import Path
import runpy
import struct
import sys
from tempfile import TemporaryDirectory

helpers = runpy.run_path(str(Path(__file__).with_name("verify-fluid-course.py")))
serve, execute, need, rows = (helpers[k] for k in ("serve", "execute", "need", "rows"))
GRID = ("0", "1000", "2000", "10000", "30000")
MODEL = "pulse-renal-stenosis-initial-v1"
SCHEMA = "simumonde-synthetic-renal-stenosis-v1"


def check(pulse, root, rust, work, send, profile, model, left, right, pool):
    payload = "\n".join((SCHEMA, "\t".join(("profile", *profile)),
                         "\t".join(("initial-state", model, left, right)),
                         *(f"sample\t{t}" for t in GRID), "")).encode("ascii")
    code, contract = send("pulse-4.4.0/check", payload)
    need(code == 200 and b"selected\trenal-blood-flow\tmL/min\n" in contract
         and f"renal-model-parameters\t{left}\t{right}\tmodel-normalized\n".encode() in contract
         and b"contract-only\tnot-executed\n" in contract, "incorrect preflight")
    direct = pool.submit(execute, [pulse, "--renal-stenosis", root, *profile,
                                  model, left, right, *GRID], work)
    cli = pool.submit(execute, [rust, "request-stdin", "run", "pulse-4.4.0",
                               pulse, root], work, payload)
    status, actual = send("pulse-4.4.0/run", payload)
    need(status == 200 and actual == cli.result(), "Rust transports differ")
    api = rows(actual)
    native = rows(direct.result())
    need(native[0][:5] == ["simumonde-native-renal-stenosis-v1", "pulse-4.4.0",
                           "4.4.0", "5e29e5b", model]
         and tuple(map(float, native[0][5:7])) == (float(left), float(right))
         and native[0][7:] == [str(len(GRID)), "no-runtime-actions"]
         and native[-1] == ["complete", GRID[-1], "no-runtime-actions"], "bad native trace")
    need(api[0] == ["simumonde-api-renal-stenosis-v1", "pulse-4.4.0", "5e29e5b",
                    model, str(len(GRID)), "no-runtime-actions", "clinical-use-unsupported"]
         and api[1] == ["renal-model-parameters", left, right, "model-normalized"]
         and len(api) == len(native) == len(GRID) + 2, "bad API trace")
    for t, n, a in zip(GRID, native[1:-1], api[2:]):
        need(len(n) == len(a) == 9 and n[:2] == a[:2] == ["observation", t]
             and [struct.pack(">d", float(x)) for x in n[2:]]
             == [struct.pack(">d", float(x)) for x in a[2:]], "mismatched native samples")
    return [float(r[-1]) for r in api[2:]], hashlib.sha256(actual).hexdigest()


def main():
    pulse, root, bio, rust = (str(Path(x).resolve(strict=True)) for x in sys.argv[1:])
    cases = []
    profiles = (("male", "39", "1.76", "72"), ("female", "41", "1.66", "62"))
    for profile, (left, right) in zip(profiles, (("0.25", "0.1"), ("0.1", "0.25"))):
        with TemporaryDirectory() as work, ThreadPoolExecutor(max_workers=2) as pool:
            with serve(rust, pulse, root, bio, work, 4, timeout=250) as send:
                def run(model, left_value, right_value):
                    return check(pulse, root, rust, work, send, profile,
                                 model, left_value, right_value, pool)

                baseline, base_hash = run("none", "0", "0")
                altered, altered_hash = run(MODEL, left, right)
        need(baseline != altered, "modeled renal flow did not differ")
        cases.append({"profile": profile[0], "baseline_sha256": base_hash,
                      "initialized_sha256": altered_hash, "matched_rows": 2 * len(GRID)})
    print(json.dumps({"scope": "fictional-pinned-training-reference-only", "cases": cases,
                      "matches_native": True, "http_equals_stdio": True,
                      "modeled_flow_differs": True, "runtime_actions": 0,
                      "clinical_validation": False}, sort_keys=True))


if __name__ == "__main__":
    main()
