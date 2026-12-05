#!/usr/bin/env python3
"""Compare matched native/stdio/HTTP courses through one modeled input."""
import hashlib
import json
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import runpy
import struct
import sys
from tempfile import TemporaryDirectory

helpers = runpy.run_path(str(Path(__file__).with_name("verify-fluid-course.py")))
serve, execute, need, rows = (helpers[k] for k in ("serve", "execute", "need", "rows"))
GRID = ("0", "1000", "2000", "10000", "30000")
BOUNDARY = "1000"
TOKEN = "boundary-observed-before-input"


def bits(values):
    return [struct.pack(">d", float(value)) for value in values]


def check(pulse, root, bio, rust, profile, model, shape, amount):
    payload = "\n".join(("simumonde-synthetic-digestive-intake-v1",
                         "\t".join(("profile", *profile)),
                         "\t".join(("initial-state", model, shape)),
                         f"water-input\t{BOUNDARY}\t{amount}",
                         *(f"sample\t{t}" for t in GRID), "")).encode("ascii")
    with TemporaryDirectory() as work, ThreadPoolExecutor(max_workers=3) as pool:
        with serve(rust, pulse, root, bio, work, 2, timeout=250) as send:
            status, declared = send("pulse-4.4.0/check", payload)
            need(status == 200 and b"selected\tstomach-water\tmL\n" in declared, "bad preflight")
            direct = [pool.submit(execute, [pulse, "--digestive-intake", root, *profile,
                                            model, shape, BOUNDARY, level, *GRID], work)
                      for level in ("0", amount)]
            cli = pool.submit(execute, [rust, "request-stdin", "run", "pulse-4.4.0",
                                       pulse, root], work, payload)
            status, actual = send("pulse-4.4.0/run", payload)
            need(status == 200 and actual == cli.result(), "Rust transports differ")
    api = rows(actual)
    need(api[0] == ["simumonde-api-digestive-intake-v1", "pulse-4.4.0", "5e29e5b",
                    model, BOUNDARY, amount, TOKEN, "clinical-use-unsupported"]
         and len(api) == 1 + 2 * len(GRID), "invalid API pair")
    observed = []
    for i, (arm, level, receipt, task) in enumerate(zip(
            ("reference", "water-input"), ("0", amount), ("reference", "applied"), direct)):
        native = rows(task.result())
        need(native[0][:5] == ["simumonde-native-digestive-intake-v1", "pulse-4.4.0", "4.4.0",
                               "5e29e5b", model]
             and bits(native[0][5:6]) == bits([shape])
             and native[0][6:] == [BOUNDARY, level, str(len(GRID)), TOKEN]
             and native[-1] == ["complete", GRID[-1], TOKEN]
             and native[3] == ["input", BOUNDARY, level, receipt], "invalid native pair")
        mapped = native[1:3] + native[4:-1]
        branch = api[1 + i * len(GRID):1 + (i + 1) * len(GRID)]
        for t, n, a in zip(GRID, mapped, branch):
            need(len(n) == 9 and len(a) == 10 and n[:2] == ["observation", t]
                 and a[:3] == ["observation", arm, t] and bits(n[2:]) == bits(a[3:]),
                 "native/API mismatch")
        observed.append(branch)
    ref, intervention = observed
    need(all(bits(a[3:]) == bits(b[3:]) for a, b in zip(ref[:2], intervention[:2])),
         "prefix diverged before input")
    need(any(float(b[-1]) > float(a[-1]) for a, b in zip(ref[2:], intervention[2:])),
         "no modeled stomach water increase after input")
    return {"profile": profile[0], "matched_rows": 2 * len(GRID),
            "response_sha256": hashlib.sha256(actual).hexdigest()}


def main():
    pulse, root, bio, rust = (str(Path(x).resolve(strict=True)) for x in sys.argv[1:])
    cases = [
        check(pulse, root, bio, rust, ("male", "39", "1.76", "72"), "none", "0", "35"),
        check(pulse, root, bio, rust, ("female", "41", "1.66", "62"),
              "pulse-hydration-initial-state-v1", "0.1", "22"),
    ]
    print(json.dumps({"scope": "fictional-digestive-model-only", "cases": cases,
                      "matches_native": True, "http_equals_stdio": True,
                      "identical_pre_input": True, "native_stomach_water_changed": True,
                      "clinical_validation": False}, sort_keys=True))


if __name__ == "__main__":
    main()
