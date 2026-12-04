#!/usr/bin/env python3
"""Compare a declared conditioned lease with separate native Pulse executions."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import runpy
import struct
import subprocess
from tempfile import TemporaryDirectory

serve = runpy.run_path(str(Path(__file__).with_name("verify-http-readiness.py")))["serve"]
PREFIX = "pulse-4.4.0/warm/"
PROFILE = ("male", "35", "1.78", "75")
CONDITION = ("chronic-anemia", "0.15")
STEPS = ((1000, "0"), (2000, "0.15"), (10000, "0"))
OPEN = ("simumonde-synthetic-conditioned-warm-session-v1\n" + "\t".join(("profile", *PROFILE))
        + "\n" + "\t".join(("condition", *CONDITION)) + "\n").encode("ascii")


def need(ok, problem):
    if not ok:
        raise RuntimeError(problem)


def bits(fields):
    return [struct.pack(">d", float(field)) for field in fields]


def receipt(reply, label):
    code, raw = reply
    need(code == 200 and raw.endswith(b"\n"), f"unexpected status {code} at {label}")
    lines = [text.split("\t") for text in raw.decode("ascii").splitlines()]
    need(lines[0][:3] == [f"simumonde-api-warm-{label}-v1", "pulse-4.4.0", "5e29e5b"]
         and len(lines[0]) == 7, "unexpected model status identity")
    need(len(lines) >= 2 and lines[1][:3] == ["initial-condition", *CONDITION]
         and len(lines[1]) == 5, "invalid baseline model receipt")
    return lines[0][3:], lines[1], lines[2:]


def lease(rust, pulse, data, bio, work):
    with serve(rust, pulse, data, bio, work, 8, timeout=145) as request:
        malformed = OPEN.replace(b"chronic-anemia", b"undeclared")
        need(request(PREFIX+"open", malformed) ==
             (400, b"simumonde-request-error-v1\tinvalid-warm-document\n"),
             "undeclared initial model was not refused")
        ready, initial, rows = receipt(request(PREFIX+"open", OPEN), "ready")
        generation, elapsed, count, baseline = ready
        need(elapsed == count == "0" and not rows, "new owner did not start at an empty cursor")
        observations = []
        last = ready
        for idx, (end, level) in enumerate(STEPS, 1):
            step = (f"simumonde-synthetic-warm-step-v1\ncursor\t{generation}\t{last[1]}\n"
                    f"step\t{end}\t{level}\n").encode("ascii")
            last, same_initial, obs = receipt(request(PREFIX+"step", step), "ack")
            need(last[0] == generation and last[1:3] == [str(end), str(idx)] and len(obs) == 1
                 and same_initial == initial, "condition or clock changed across a step")
            observations.extend(obs)
        current, current_initial, last_obs = receipt(request(PREFIX+"status"), "status")
        need(current == last and current_initial == initial and last_obs == observations[-1:],
             "status did not recover exact observation and starting markers")
        close = f"simumonde-synthetic-warm-close-v1\ncursor\t{generation}\t{last[1]}\n".encode("ascii")
        closed, closed_initial, closed_obs = receipt(request(PREFIX+"close", close), "closed")
        need(closed == last and closed_initial == initial and closed_obs == observations[-1:],
             "close disagreed with the observed cursor")
        need(request(PREFIX+"status") == (409, b"simumonde-request-error-v1\twarm-session-absent\n"),
             "closed owner remained active")
    return baseline, initial, observations


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("pulse_probe", "pulse_data_root", "biogears_probe", "rust_probe"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    pulse, data, bio, rust = [str(x.resolve(strict=True)) for x in vars(args).values()]
    program = [pulse, "--condition-program", *CONDITION, data, *PROFILE, "exercise", "0",
               "program", "0:0", "1000:0.15", "2000:0", "--", "1000", "2000", "10000"]
    baseline_case = [pulse, "--condition-baseline", data, *PROFILE, "none", "0", "1", *CONDITION]
    with TemporaryDirectory() as work:
        with ThreadPoolExecutor(max_workers=3) as pool:
            separate = pool.submit(subprocess.run, program, cwd=work, capture_output=True,
                                   timeout=145, check=True)
            markers = pool.submit(subprocess.run, baseline_case, cwd=work, capture_output=True,
                                  timeout=145, check=True)
            active = pool.submit(lease, rust, pulse, data, bio, work)
            expected = separate.result().stdout.decode("ascii").splitlines()
            before = markers.result().stdout.decode("ascii").strip("\n").split("\t")
            baseline, initial, actual = active.result()
    header = expected[0].split("\t")
    need(header[:5] == ["pulse-conditioned-program-v1", "4.4.0", "5e29e5b", "4", CONDITION[0]]
         and bits(header[5:]) == bits(CONDITION[1:]) and len(expected) == 5, "unexpected direct model")
    need(before[:5] == ["simumonde-native-condition-baseline-v1","pulse-4.4.0","4.4.0","5e29e5b",CONDITION[0]]
         and len(before) == 12, "invalid separate marker baseline")
    need(bits(expected[1].split("\t")[1:2]) == bits((baseline,))
         and bits(before[6:7]) == bits((baseline,))
         and bits(before[7:9]) == bits(initial[3:5]) and len(actual) == 3,
         "wrong baseline or row count")
    for raw, observed in zip(expected[2:], actual):
        e = raw.split("\t")
        need(e[0] == observed[1] and bits(e[1:]) == bits(observed[3:6]),
             "leased owner did not match separate native conditioned program")
    print(json.dumps({"scope": "simumonde-native-conditioned-warm-http-v1",
                      "matching_independent_conditioned_rows": 3,
                      "matching_initial_native_markers": 2, "undeclared_condition_refused": True,
                      "one_lease_across_requests": True, "confirmed_close": True,
                      "clinical_validation": False}, sort_keys=True))


if __name__ == "__main__":
    main()
