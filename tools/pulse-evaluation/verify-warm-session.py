#!/usr/bin/env python3
"""Exercise a real one-owner native Pulse model through the local plan API."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import math
from pathlib import Path
import runpy
import struct
import subprocess
from tempfile import TemporaryDirectory

serve = runpy.run_path(str(Path(__file__).with_name("verify-http-readiness.py")))["serve"]
PROFILE = ("male", "35", "1.78", "75")
STEPS = (("1000", "0"), ("2000", "0.15"), ("10000", "0"))


def need(ok, problem):
    if not ok:
        raise RuntimeError(problem)


def bits(fields):
    return [struct.pack(">d", float(field)) for field in fields]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("pulse_probe", "pulse_data_root", "biogears_probe", "rust_probe"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    pulse, data, bio, rust = [str(x.resolve(strict=True)) for x in vars(args).values()]
    events = "".join(f"step\t{end}\t{level}\n" for end, level in STEPS)
    payload = ("simumonde-synthetic-warm-plan-v1\n" + "\t".join(("profile", *PROFILE)) + "\n" +
               events).encode("ascii")
    direct_warm = [pulse, "--warm-session", data, *PROFILE, "none", "0", "0.1"]
    direct_program = [pulse, data, *PROFILE, "exercise", "0", "program", "0:0", "1000:0.15",
                      "2000:0", "--", *(end for end, _ in STEPS)]
    with TemporaryDirectory() as work:
        with serve(rust, pulse, data, bio, work, 3, timeout=145) as request:
            need(request("pulse-4.4.0/check", payload) ==
                 (200, b"simumonde-request-check-v1\tpulse-4.4.0\twarm-plan\tcontract-only\tnot-executed\n"),
                 "invalid preflight")
            need(request("independent/run", payload) ==
                 (422, b"simumonde-request-error-v1\tunsupported-request\n"),
                 "the second provider did not declare warm stepping")
            with ThreadPoolExecutor(max_workers=3) as pool:
                raw = pool.submit(subprocess.run, direct_warm, cwd=work, input=(events+"quit\n").encode("ascii"),
                                  capture_output=True, timeout=145, check=True)
                scheduled = pool.submit(subprocess.run, direct_program, cwd=work, capture_output=True,
                                        timeout=145, check=True)
                http = pool.submit(request, "pulse-4.4.0/run", payload)
                native = raw.result().stdout
                reference = scheduled.result().stdout
                status, result = http.result()
            need(status == 200 and result, "API did not complete the warm plan")
        a = [line.split("\t") for line in native.decode("ascii").splitlines()]
        b = [line.split("\t") for line in result.decode("ascii").splitlines()]
        c = [line.split("\t") for line in reference.decode("ascii").splitlines()]
        need(a[0][:3] == ["simumonde-native-warm-session-v1", "4.4.0", "5e29e5b"]
             and a[-1] == ["complete", "3", "10000"] and len(a) == 5, "invalid native warm transcript")
        need(b[0][:4] == ["simumonde-warm-session-result-v1", "pulse-4.4.0", "4.4.0", "5e29e5b"]
             and b[0][5:] == ["3", "session-ends-after-plan"] and len(b) == 4, "invalid API transcript")
        need(c[0] == ["pulse-program-v1", "4.4.0", "5e29e5b", "4"] and len(c) == 5,
             "invalid independent scheduled transcript")
        need(bits(a[0][3:4]) == bits(b[0][4:5]) == bits(c[1][1:2]), "initial clocks differ")
        advances = []
        matches = 0
        for expected, direct, wrapped, independent in zip(STEPS, a[1:-1], b[1:], c[2:]):
            end, level = expected
            need(direct[:2] == wrapped[:2] == ["step", end] and independent[0] == end,
                 "output step mismatch")
            need(bits(direct[2:3]) == bits(wrapped[2:3]) == bits((level,)), "unexpected control")
            need(bits(direct[3:6]) == bits(wrapped[3:6]), "actual warm observations differ across interfaces")
            need(math.isclose(float(direct[3]) - float(a[0][3]), int(end)/1000,
                              rel_tol=0.0, abs_tol=1e-8), "one native clock failed to advance")
            matches += bits(direct[3:6]) == bits(independent[1:4])
            need(int(wrapped[6]) > 0, "missing applied and advance wall-time measurement")
            advances.append(int(wrapped[6]))
    print(json.dumps({"scope": "simumonde-warm-native-plan-local-http-v1",
                      "one_native_session": True, "matching_warm_output_rows": 3,
                      "matching_independent_scheduled_rows": matches,
                      "elapsed_simulation_ms": int(STEPS[-1][0]), "advance_microseconds": advances,
                      "init_excluded_from_advance_times": True, "retained_between_http_requests": False,
                      "clinical_validation": False}, sort_keys=True))


if __name__ == "__main__":
    main()
