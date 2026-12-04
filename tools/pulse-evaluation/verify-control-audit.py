#!/usr/bin/env python3
"""Check optional native Pulse acknowledgments against direct synthetic execution."""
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
CONDITION = ("chronic-anemia", "0.15")
EVENTS = (("0", "0"), ("400", "0.15"), ("3000", "0"))
SAMPLES = ("200", "400", "3000", "5000")


def need(ok, problem):
    if not ok:
        raise RuntimeError(problem)


def same_bits(actual, expected):
    return [struct.pack(">d", float(x)) for x in actual] == [
        struct.pack(">d", float(x)) for x in expected
    ]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("pulse_probe", "pulse_data_root", "biogears_probe", "rust_probe"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    pulse, data, bio, rust = [str(x.resolve(strict=True)) for x in vars(args).values()]
    rows = [("simumonde-synthetic-conditioned-audit-v1",), ("profile", *PROFILE),
            ("condition", *CONDITION), ("control", "exercise"),
            *(("event", *event) for event in EVENTS), *(("sample", point) for point in SAMPLES)]
    source = ("\n".join("\t".join(row) for row in rows) + "\n").encode("ascii")
    base = [pulse, "--audit-condition-program", *CONDITION, data, *PROFILE, "exercise", "0", "program"]
    direct_command = [*base, *(f"{t}:{level}" for t, level in EVENTS), "--", *SAMPLES]
    with TemporaryDirectory() as work:
        with serve(rust, pulse, data, bio, work, 3, timeout=145) as request:
            expected_check = (200, b"simumonde-request-check-v1\tpulse-4.4.0\tconditioned-control-audit\tcontract-only\tnot-executed\n")
            need(request("pulse-4.4.0/check", source) == expected_check,
                 "missing audit declaration")
            need(request("independent/run", source) ==
                 (422, b"simumonde-request-error-v1\tunsupported-request\n"),
                 "audit wrongly inferred for the other provider")
            with ThreadPoolExecutor(max_workers=2) as pool:
                native = pool.submit(subprocess.run, direct_command, cwd=work, capture_output=True,
                                     timeout=145, check=True)
                http = pool.submit(request, "pulse-4.4.0/run", source)
                expected = native.result().stdout
                status, response = http.result()
            need(status == 200 and len(response) < 8192, "native wire was not accepted")
        direct = [line.split("\t") for line in expected.decode("ascii").splitlines()]
        api = [line.split("\t") for line in response.decode("ascii").splitlines()]
        need(direct[0][:4] == ["pulse-conditioned-audit-v1", "4.4.0", "5e29e5b", "5"]
             and direct[0][4] == CONDITION[0] and same_bits(direct[0][5:6], CONDITION[1:])
             and direct[0][6:] == ["exercise", "3"], "wrong native header")
        need(api[0] == ["simumonde-conditioned-control-audit-v1", "pulse-4.4.0", "4.4.0",
                        "5e29e5b", *CONDITION, "exercise", "5", "3",
                        "observation-before-boundary-control"], "wrong API header")
        need(len(direct) == len(api) == 9, "wrong sample or acknowledgment count")
        for a, b in zip(direct[1:6], api[1:6]):
            need(len(a) == 4 and len(b) == 5 and b[:2] == ["sample", a[0]]
                 and same_bits(a[1:], b[2:]), "sample does not match direct native result")
        origin = float(direct[1][1])
        for a, b, (offset, level) in zip(direct[6:], api[6:], EVENTS):
            need(len(a) == len(b) == 4 and a[:2] == b[:2] == ["accepted-control", offset]
                 and same_bits(a[2:], b[2:]) and same_bits(a[2:3], (level,))
                 and math.isclose(float(a[-1]) - origin, int(offset) / 1000.,
                                  rel_tol=0.0, abs_tol=1e-8), "wrong committed native clock")
        coincident = sum(1 for sample in direct[1:6] if any(
            sample[0] == event[1] and same_bits(sample[1:2], event[3:])
            for event in direct[6:]))
        need(coincident == 3, "missing coincident observation clocks")
    print(json.dumps({"scope": "simumonde-native-control-audit-v1", "accepted_controls": 3,
                      "matching_native_observations": 5, "coincident_clocks": coincident,
                      "no_provider_fallback": True, "clinical_validation": False},
                     sort_keys=True))


if __name__ == "__main__":
    main()
