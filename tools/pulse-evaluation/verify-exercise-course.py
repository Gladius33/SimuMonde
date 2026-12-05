#!/usr/bin/env python3
"""Compare BioGears control/withdrawal through the two local Rust transports."""
from concurrent.futures import ThreadPoolExecutor
from tempfile import TemporaryDirectory
import hashlib
import json
from pathlib import Path
import runpy
import sys

shared = runpy.run_path(str(Path(__file__).with_name("verify-digestive-intake.py")))
serve, execute, need, rows, bits = (shared[k] for k in ("serve", "execute", "need", "rows", "bits"))
GRID = ("0", "1000", "2000", "5000", "10000", "20000")
START, STOP = "1000", "5000"
TOKEN = "boundary-observed-before-control"


def check(native, pulse, data, rust, profile, level):
    request = "\n".join(("simumonde-synthetic-exercise-course-v1",
                         "\t".join(("profile", *profile)), f"exercise\t{START}\t{STOP}\t{level}",
                         *(f"sample\t{t}" for t in GRID), "")).encode("ascii")
    with TemporaryDirectory() as work, ThreadPoolExecutor(max_workers=3) as pool:
        native_dirs = [Path(work) / x for x in ("ref", "exercise")]
        for d in native_dirs:
            d.mkdir()
        with serve(rust, pulse, data, native, work, 3, timeout=250) as send:
            status, declared = send("biogears-8.2.0/check", request)
            need(status == 200 and b"selected\tmean-arterial-pressure\tmmHg\n" in declared, "bad preflight")
            wrong, _ = send("pulse-4.4.0/check", request)
            need(wrong == 422, "wrong provider accepted")
            native_runs = [
                pool.submit(execute, [native, "--exercise-course", *profile, START, STOP,
                                      amount, *GRID], directory)
                for amount, directory in zip(("0", level), native_dirs)
            ]
            cli = pool.submit(execute, [rust, "request-stdin", "run", "biogears-8.2.0",
                                       native, work], work, request)
            status, actual = send("biogears-8.2.0/run", request)
            need(status == 200 and actual == cli.result(), "different local transports")
    out = rows(actual)
    need(out[0] == ["simumonde-api-exercise-course-v1", "biogears-8.2.0", "4195c28b",
                    START, STOP, level, "20", str(len(GRID)), TOKEN, "clinical-use-unsupported"]
         and len(out) == 1 + 2 * len(GRID), "invalid API trace")
    values = []
    for arm_i, (kind, amount, job) in enumerate(zip(("reference", "exercise"), ("0", level), native_runs)):
        n = rows(job.result())
        need(n[0][:6] == ["simumonde-native-exercise-course-v1", "biogears-8.2.0",
                          "8.2.0+1", "4195c28b", START, STOP]
             and bits(n[0][6:7]) == bits([amount])
             and n[0][7:] == ["20", str(len(GRID)), TOKEN]
             and n[-1] == ["complete", GRID[-1], TOKEN], "invalid native trace")
        actions = [x for x in n if x[0] == "control"]
        need([x[1] for x in actions] == [START, STOP]
             and bits([x[2] for x in actions]) == bits([amount, "0"])
             and [x[3] for x in actions] == (["begun", "ended"] if arm_i else ["reference"] * 2),
             "invalid onset/withdrawal receipts")
        chosen = out[1 + arm_i * len(GRID):1 + (arm_i + 1) * len(GRID)]
        for t, direct, api in zip(GRID, [x for x in n if x[0] == "observation"], chosen, strict=True):
            need(len(direct) == 6 and len(api) == 7 and direct[:2] == ["observation", t]
                 and api[:3] == ["observation", kind, t] and bits(direct[2:]) == bits(api[3:]),
                 "native observations differ")
        values.append([bits(x[3:]) for x in chosen])
    need(values[0][:2] == values[1][:2] and values[0][2:] != values[1][2:],
         "expected identical prefix and distinct active course")
    return {"profile": profile[0], "matched_rows": 2 * len(GRID),
            "response_sha256": hashlib.sha256(actual).hexdigest()}


def main():
    native, pulse, data, rust = (str(Path(x).resolve(strict=True)) for x in sys.argv[1:])
    cases = [check(native, pulse, data, rust, ("male", "39", "1.76", "72"), "0.15"),
             check(native, pulse, data, rust, ("female", "41", "1.66", "62"), "0.2")]
    print(json.dumps({"scope": "fictional-biogears-exercise-only", "cases": cases,
                      "matches_native": True, "http_equals_stdio": True, "native_onset_and_withdrawal": True,
                      "causal_prefix_exact": True, "clinical_validation": False}, sort_keys=True))


if __name__ == "__main__":
    main()
