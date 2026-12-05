#!/usr/bin/env python3
"""Compare bounded training-only fluid observations against the pinned native probe."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
from pathlib import Path
import runpy
import struct
import subprocess
from tempfile import TemporaryDirectory

serve = runpy.run_path(str(Path(__file__).with_name("verify-http-readiness.py")))["serve"]
grid = ("0", "1000", "10000", "30000", "60000")
conditions = (("none", "0"), ("pulse-hydration-initial-state-v1", "0.1"))
profiles = (("male", "39", "1.76", "72"), ("female", "41", "1.66", "62"))


def need(ok, problem):
    if not ok:
        raise RuntimeError(problem)


def rows(data):
    return [line.split("\t") for line in data.decode("ascii").splitlines()]


def execute(command, cwd, payload=None):
    process = subprocess.run(command, cwd=cwd, input=payload, capture_output=True,
                             timeout=255, check=True)
    need(not process.stderr, "unexpected model diagnostic")
    return process.stdout


def exercise(pulse, root, bio, rust, profile, model, shape, renal):
    scope = "renal" if renal else "fluid"
    request = "\n".join((f"simumonde-synthetic-{scope}-course-v1",
                         "\t".join(("profile", *profile)),
                         "\t".join(("initial-state", model, shape)),
                         *(f"sample\t{time}" for time in grid), "")).encode("ascii")
    with TemporaryDirectory() as work:
        with serve(rust, pulse, root, bio, work, 3, timeout=250) as send:
            code, preflight = send("pulse-4.4.0/check", request)
            need(code == 200 and b"contract-only\tnot-executed\n" in preflight
                 and f"fluid-model\t{model}\tinitial-state-only\tno-runtime-actions\n".encode() in preflight,
                 "invalid preflight")
            if renal:
                need(b"selected\tglomerular-filtration\tmL/min\n" in preflight
                     and b"selected\turine-production\tmL/min\n" in preflight, "missing renal units")
            need(send("independent/run", request) ==
                 (422, b"simumonde-request-error-v1\tunsupported-request\n"),
                 "unrelated engine was admitted")
            with ThreadPoolExecutor(max_workers=2) as pool:
                baseline = pool.submit(execute, [pulse, f"--{scope}-course", root, *profile,
                                                model, shape, *grid], work)
                local = pool.submit(execute, [rust, "request-stdin", "run", "pulse-4.4.0",
                                             pulse, root], work, request)
                code, observed = send("pulse-4.4.0/run", request)
                need(code == 200 and observed == local.result(), "local transports differ")
                direct = rows(baseline.result())
    api = rows(observed)
    need(direct[0][:5] == [f"simumonde-native-{scope}-course-v1", "pulse-4.4.0",
                           "4.4.0", "5e29e5b", model]
         and float(direct[0][5]) == float(shape)
         and direct[0][6:] == [str(len(grid)), "no-runtime-actions"]
         and direct[-1] == ["complete", grid[-1], "no-runtime-actions"],
         "invalid native contract")
    need(api[0] == [f"simumonde-api-{scope}-course-v1", "pulse-4.4.0", "5e29e5b",
                    model, str(len(grid)), "no-runtime-actions", "clinical-use-unsupported"]
         and len(api) == len(direct) - 1 == len(grid) + 1,
         "invalid API contract")
    observed_values = []
    for expected, native, received in zip(grid, direct[1:-1], api[1:]):
        prefix = ["observation", expected]
        need(native[:2] == received[:2] == prefix
             and len(native) == len(received) == (8 if renal else 6), "inconsistent sample shape")
        need([struct.pack(">d", float(value)) for value in native[2:]]
             == [struct.pack(">d", float(value)) for value in received[2:]],
             "direct observations and API differ")
        observed_values.append(tuple(float(v) for v in received[3:]))
    need(observed_values[0] != observed_values[-1], "native state did not evolve")
    return observed_values, hashlib.sha256(observed).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("pulse_probe", "pulse_data_root", "biogears_probe", "rust_probe"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--renal", action="store_true")
    args = parser.parse_args()
    base = [str(getattr(args, name).resolve(strict=True)) for name in
            ("pulse_probe", "pulse_data_root", "biogears_probe", "rust_probe")]
    cases = []
    for profile in profiles:
        (neutral, n), (shaped, s) = [exercise(*base, profile, *state, args.renal) for state in conditions]
        need(neutral[0] != shaped[0] and neutral[-1] != shaped[-1],
             "initial-condition runs were indistinguishable")
        cases.append({"profile": profile[0], "neutral_sha256": n,
                      "initialized_sha256": s, "matched_rows": 2 * len(grid)})
    print(json.dumps({"scope": "fictional-pinned-training-reference-only", "cases": cases,
                      "pulse_revision": "5e29e5b", "runtime_actions": 0,
                      "matches_native": True, "http_equals_stdio": True,
                      "clinical_validation": False, "renal_rates": args.renal}, sort_keys=True))


if __name__ == "__main__":
    main()
