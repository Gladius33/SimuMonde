#!/usr/bin/env python3
"""Compare Rust worker transport to the independently verified local provider."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess
from tempfile import TemporaryDirectory

from evaluate import verify
from inert_exchange import SCHEMA, require

CASES = (
    (64, 8, "0.12", (0, 500, 1300, 2500, 5000)),
    (0.35, 17.2, "2.1", (0, 7, 170, 890, 3000, 15000)),
)


def run(program, *args, cwd, payload=None, environment=None, expected=0):
    result = subprocess.run([program,*args], cwd=cwd, input=payload, env=environment,
                            capture_output=True, timeout=60, check=False)
    require(result.returncode == expected, "unexpected tool status: " + repr(result.stderr[:160]))
    require(len(result.stdout) <= 16384, "tool output outside verifier bound")
    return result.stdout


def bits(row):
    return struct.pack("!3d",*row)


def test(root, api, python, module, library):
    worker = Path(__file__).with_name("worker_inert_stdio.py").resolve()
    standalone = worker.with_name("evaluate.py")
    env = {"PATH":os.defpath,"LC_ALL":"C","LD_LIBRARY_PATH":str(library),"PYTHONPATH":str(module),
           "PYTHONDONTWRITEBYTECODE":"1"}
    result = []
    for i, (a,b,rate,grid) in enumerate(CASES):
        raw = ("\n".join((SCHEMA,f"initial-inert-amount\t{a}\t{b}",f"forward-rate-per-sec\t{rate}",
                           *(f"sample-ms\t{x}" for x in grid),""))).encode()
        request = root / f"case-{i}.tsv"
        request.write_bytes(raw)
        saved = run(python,"-B",standalone,"run",request,cwd=root,environment=env)
        checked_request, record = verify(saved)
        require(checked_request == raw, "independent receipt input differs")
        check = run(api,"inert-sbml-check-stdin",cwd=root,payload=raw)
        require(check == f"simumonde-inert-sbml-preflight-v1\tinert-mathematical-reference-only\tnot-executed\t{len(grid)}\n".encode(),
                "unexpected preflight")
        actual = run(api,"inert-sbml-run-stdin",python,worker,module,library,cwd=root,payload=raw,
                     environment={"PATH":os.defpath,"LC_ALL":"C","PYTHONPATH":"/not-used-by-worker"})
        rows = [line.split(b"\t")[1:] for line in actual.splitlines() if line.startswith(b"sample\t")]
        require(len(rows) == len(grid) and [int(r[0]) for r in rows] == list(grid)
                and all(bits(tuple(map(float,row[1:]))) == bits(expected)
                        for row,expected in zip(rows,record["rows"],strict=True)),
                "Rust transport changed the native sample values")
        wrapped = b"simumonde-fictional-study-router-v1\nengine\troadrunner-2.11.0\n\n"+raw
        label = b"simumonde-fictional-study-route-v1\troadrunner-2.11.0\tbounded-inert-sbml-mathematics-only"
        planned = run(api,"local-study-check-stdin",cwd=root,payload=wrapped)
        require(planned==label+b"\tcontract-only-not-executed\tno-fallback-no-coupling\n"+check,
                "explicit router preflight differs")
        routed = run(api,"local-study-run-stdin",python,worker,module,library,cwd=root,payload=wrapped,
                     environment={"PATH":os.defpath,"LC_ALL":"C","PYTHONPATH":"/not-used-by-worker"})
        require(routed==label+b"\tnative-result\tno-fallback-no-coupling\n"+actual,
                "explicit router changed verified direct samples")
        result.append({"points":len(rows),"full_output_sha256":hashlib.sha256(actual).hexdigest(),
                       "matches_independent_native_receipt":True,"routed_equals_direct":True})
    rejected = run(api,"inert-sbml-run-stdin", "/nonexistent",worker,module,library,cwd=root,
                   payload=raw.replace(b"initial-inert-amount",b"patient-sensitivity"),expected=2)
    require(not rejected,"out-of-scope request produced output")
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("api","python","module","library"):
        parser.add_argument("--"+key,type=Path,required=True)
    arg = parser.parse_args()
    paths = [arg.api.resolve(strict=True),arg.python.resolve(strict=True),arg.module.resolve(strict=True),
             arg.library.resolve(strict=True)]
    with TemporaryDirectory(prefix="simumonde-sbml-rust-") as w:
        cases = test(Path(w),*paths)
    print(json.dumps({"scope":"bounded-inert-sbml-rust-reference","cases":cases,
                      "clinical_validation":False,"runtime_dependency_added":False,
                      "unsupported_request_refused":True},sort_keys=True))


if __name__ == "__main__":
    main()
