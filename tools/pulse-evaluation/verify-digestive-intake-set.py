#!/usr/bin/env python3
"""Verify one shared reference against two or three fictitious native inputs."""
from concurrent.futures import ThreadPoolExecutor
from tempfile import TemporaryDirectory
import hashlib
import json
from pathlib import Path
import runpy
import sys

shared = runpy.run_path(str(Path(__file__).with_name("verify-digestive-intake.py")))
serve, execute, need, rows, bits = (shared[k] for k in ("serve", "execute", "need", "rows", "bits"))
GRID = ("0", "1000", "2000", "10000", "30000")
TOKEN = "boundary-observed-before-input"


def check(native, data, bio, rust, profile, model, shape, alternatives):
    payload = "\n".join(("simumonde-synthetic-digestive-intake-set-v1",
                         "\t".join(("profile", *profile)),
                         "\t".join(("initial-state", model, shape)),
                         *("\t".join(("arm", *a)) for a in alternatives),
                         *(f"sample\t{t}" for t in GRID), "")).encode("ascii")
    cases = [("reference", alternatives[0][1], "0"), *alternatives]
    with TemporaryDirectory() as work, ThreadPoolExecutor(max_workers=5) as pool:
        with serve(rust, native, data, bio, work, 2, timeout=250) as send:
            status, declared = send("pulse-4.4.0/check", payload)
            need(status == 200 and b"required-native-driver\tdigestive-intake-pair\n" in declared,
                 "incorrect preflight")
            direct = [pool.submit(execute, [native, "--digestive-intake", data, *profile,
                                            model, shape, boundary, amount, *GRID], work)
                      for _, boundary, amount in cases]
            cli = pool.submit(execute, [rust, "request-stdin", "run", "pulse-4.4.0",
                                       native, data], work, payload)
            status, actual = send("pulse-4.4.0/run", payload)
            need(status == 200 and actual == cli.result(), "different local transports")
    wire = iter(rows(actual))
    need(next(wire) == ["simumonde-api-digestive-intake-set-v1", "pulse-4.4.0", "5e29e5b",
                        str(len(alternatives)), str(len(GRID)), TOKEN, "clinical-use-unsupported"],
         "incorrect set header")
    reference = []
    for (name, boundary, amount), task in zip(cases, direct):
        n = rows(task.result())
        need(n[0][:5] == ["simumonde-native-digestive-intake-v1", "pulse-4.4.0", "4.4.0",
                          "5e29e5b", model] and bits(n[0][5:6]) == bits([shape])
             and n[0][6:] == [boundary, amount, str(len(GRID)), TOKEN]
             and n[-1] == ["complete", GRID[-1], TOKEN], "invalid native header/footer")
        ack = [row for row in n if row[0] == "input"]
        need(ack == [["input", boundary, amount, "reference" if name == "reference" else "applied"]],
             "invalid causality receipt")
        wanted = ["reference", "no-input"] if name == "reference" else [
            "intake-arm", name, boundary, amount, "mL"]
        need(next(wire) == wanted, "reference count or arm order is wrong")
        branch = [next(wire) for _ in GRID]
        for t, nrow, a in zip(GRID, [x for x in n if x[0] == "observation"], branch, strict=True):
            need(len(nrow) == 9 and len(a) == 10 and nrow[:2] == ["observation", t]
                 and a[:3] == ["observation", name, t] and bits(nrow[2:]) == bits(a[3:]),
                 "native values disagree")
        if name == "reference":
            reference = branch
        else:
            split = GRID.index(boundary) + 1
            need(all(bits(x[3:]) == bits(y[3:]) for x, y in zip(reference[:split], branch[:split]))
                 and any(float(y[-1]) > float(x[-1]) for x, y in zip(reference[split:], branch[split:])),
                 "pre-input mismatch or no modeled response")
    need(next(wire, None) is None, "unexpected trailing data")
    return {"profile": profile[0], "input_arms": len(alternatives), "matched_rows": len(cases) * len(GRID),
            "response_sha256": hashlib.sha256(actual).hexdigest()}


def main():
    native, data, bio, rust = (str(Path(x).resolve(strict=True)) for x in sys.argv[1:])
    outputs = [
        check(native, data, bio, rust, ("male", "39", "1.76", "72"), "none", "0",
              [("early", "1000", "30"), ("later", "2000", "30"), ("smaller", "1000", "22")]),
        check(native, data, bio, rust, ("female", "41", "1.66", "62"),
              "pulse-hydration-initial-state-v1", "0.1",
              [("first", "2000", "21"), ("second", "1000", "35")]),
    ]
    print(json.dumps({"scope": "fictional-digestive-model-only", "cases": outputs,
                      "matches_native": True, "http_equals_stdio": True, "one_reference_per_set": True,
                      "causal_prefix_exact": True, "clinical_validation": False}, sort_keys=True))


if __name__ == "__main__":
    main()
