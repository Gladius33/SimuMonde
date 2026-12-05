#!/usr/bin/env python3
"""Verify a fictional external event using separately run pinned Pulse instances."""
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
EVENT = "pulse-airway-obstruction-v1"
SCHEMA = "simumonde-synthetic-airway-transition-v1"
CASES = (
    (("male", "39", "1.76", "72"), "1000", "0.35", ("0", "1000", "2000", "5000", "10000", "20000")),
    (("female", "41", "1.66", "62"), "1020", "0.2", ("0", "1020", "2200", "6000", "10000")),
)


def need(ok, problem):
    if not ok:
        raise RuntimeError(problem)


def wire(profile, event, onset, magnitude, grid):
    return "".join((
        SCHEMA, "\n", "\t".join(("profile", *profile)), "\n",
        "\t".join(("event", event, onset, magnitude)), "\n",
        *(f"sample\t{t}\n" for t in grid),
    )).encode("ascii")


def bits(values):
    return tuple(struct.pack(">d", float(value)) for value in values)


def rows(raw):
    return [line.split("\t") for line in raw.decode("ascii").splitlines()]


def execute(command, cwd, payload=None):
    process = subprocess.run(command, cwd=cwd, input=payload, capture_output=True,
                             timeout=175, check=True)
    need(not process.stderr, "unexpected model diagnostic")
    return process.stdout


def verify_case(pulse, root, bio, rust, case):
    profile, onset, magnitude, grid = case
    event = wire(profile, EVENT, onset, magnitude, grid)
    control = wire(profile, "none", onset, "0", grid)
    with TemporaryDirectory() as work:
        with serve(rust, pulse, root, bio, work, 4, timeout=165) as request:
            code, preflight = request("pulse-4.4.0/check", event)
            need(code == 200 and b"contract-only\tnot-executed\n" in preflight
                 and b"boundary-observed-before-event\n" in preflight
                 and b"selected\tmodeled-blood-oxygen-saturation\tfraction\n" in preflight,
                 "wrong declared contract")
            need(request("independent/run", event) ==
                 (422, b"simumonde-request-error-v1\tunsupported-request\n"),
                 "asymmetric model was admitted to both providers")
            with ThreadPoolExecutor(max_workers=4) as pool:
                base = [pulse, "--airway-transition", root, *profile]
                direct_event = pool.submit(execute, [*base, EVENT, onset, magnitude, *grid], work)
                direct_control = pool.submit(execute, [*base, "none", onset, "0", *grid], work)
                stdin = pool.submit(execute, [rust, "request-stdin", "run", "pulse-4.4.0", pulse, root],
                                    work, event)
                code, target = request("pulse-4.4.0/run", event)
                need(code == 200 and target == stdin.result(), "local transports differ")
                code, neutral = request("pulse-4.4.0/run", control)
                need(code == 200, "neutral reference did not run")
                raw_event, raw_neutral = direct_event.result(), direct_control.result()
    a, b = rows(target), rows(neutral)
    for received, direct, label, level, completion in (
        (a, rows(raw_event), EVENT, magnitude, "event-accepted"),
        (b, rows(raw_neutral), "none", "0", "no-event"),
    ):
        need(received[0] == [
            "simumonde-api-airway-transition-v1", "pulse-4.4.0", "5e29e5b",
            label, onset, level, str(len(grid)), completion,
            "boundary-observed-before-event", "clinical-use-unsupported",
        ], "wrong API identity, input or declared scope")
        need(direct[0][:4] == [
            "simumonde-native-airway-transition-v1", "pulse-4.4.0", "4.4.0", "5e29e5b",
        ] and direct[-1] == ["complete", grid[-1], completion], "wrong direct native receipt")
        need(len(received) == len(grid) + 1 and len(direct) == len(grid) + 2, "wrong row count")
        for expect, actual, raw in zip(grid, received[1:], direct[1:-1]):
            need(actual[:2] == raw[:2] == ["observation", expect]
                 and bits(actual[2:]) == bits(raw[2:]), "native output did not match Rust")
    first = None
    for event_row, neutral_row in zip(a[1:], b[1:]):
        if int(event_row[1]) <= int(onset):
            need(bits(event_row[2:]) == bits(neutral_row[2:]),
                 "pre-event observation changed")
        elif first is None and bits(event_row[3:]) != bits(neutral_row[3:]):
            first = int(event_row[1])
    need(first is not None, "control changed without an observed model response")
    return {"onset_ms": int(onset), "samples_per_arm": len(grid),
            "first_observed_difference_ms": first,
            "selected_trace_sha256": hashlib.sha256(target).hexdigest(),
            "compared_native_rows": 2 * len(grid)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("pulse_probe", "pulse_data_root", "biogears_probe", "rust_probe"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    pulse, root, bio, rust = [str(x.resolve(strict=True)) for x in vars(args).values()]
    result = [verify_case(pulse, root, bio, rust, case) for case in CASES]
    print(json.dumps({"scope": "simumonde-native-airway-transition-verification-v1",
                      "pulse_revision": "5e29e5b", "cases": result,
                      "matching_independent_native_rows": sum(row["compared_native_rows"] for row in result),
                      "http_equals_stdio": True, "external_trigger_only": True,
                      "intrinsic_disease_progression": False, "treatment_tested": False,
                      "clinical_validation": False}, sort_keys=True))


if __name__ == "__main__":
    main()
