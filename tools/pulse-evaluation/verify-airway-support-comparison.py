#!/usr/bin/env python3
"""Check optional fictional support pairing against each named native branch."""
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
ACTIONS = ("pulse-default-virtual-support-v1", "pulse-alternate-virtual-support-v1")
SHOWCASE = "pulse-showcase-inhaled-training-v1"
SCHEMA = "simumonde-synthetic-airway-support-comparison-v1"
CASES = (
    (("male", "39", "1.76", "72"), "1000", "0.35", "10000",
     ("0", "1000", "2000", "5000", "10000", "12000", "15000", "20000", "30000")),
    (("female", "41", "1.66", "62"), "1020", "0.2", "8200",
     ("0", "1020", "2200", "8200", "10000", "16000", "25000")),
)


def need(ok, problem):
    if not ok:
        raise RuntimeError(problem)


def bits(values):
    return tuple(struct.pack(">d", float(value)) for value in values)


def rows(data):
    return [line.split("\t") for line in data.decode("ascii").splitlines()]


def execute(command, cwd, payload=None):
    process = subprocess.run(command, cwd=cwd, input=payload, capture_output=True,
                             timeout=255, check=True)
    need(not process.stderr, "unexpected model diagnostic")
    return process.stdout


def exercise(pulse, root, bio, rust, case, action):
    profile, onset, magnitude, when, grid = case
    request = "\n".join((SCHEMA, "\t".join(("profile", *profile)),
                         "\t".join(("event", EVENT, onset, magnitude)),
                         "\t".join(("support", action, when)),
                         *(f"sample\t{time}" for time in grid), "")).encode("ascii")
    with TemporaryDirectory() as work:
        with serve(rust, pulse, root, bio, work, 3, timeout=250) as send:
            code, preflight = send("pulse-4.4.0/check", request)
            need(code == 200 and b"contract-only\tnot-executed\n" in preflight
                 and f"support-model\t{action}\t".encode() in preflight
                 and b"no-care-settings\tboundary-observed-before-event\n" in preflight,
                 "invalid preflight")
            need((b"matching-native-build-with-pinned-upstream-showcase" in preflight) == (action == SHOWCASE),
                 "upstream optional dependency was not declared precisely")
            need(send("independent/run", request) ==
                 (422, b"simumonde-request-error-v1\tunsupported-request\n"),
                 "asymmetric model was admitted to both providers")
            with ThreadPoolExecutor(max_workers=3) as pool:
                base = [pulse, "--airway-support-comparison-arm", root, *profile,
                        EVENT, onset, magnitude]
                direct_ref = pool.submit(execute, [*base, "none", when, *grid], work)
                direct_alt = pool.submit(execute, [*base, action, when, *grid], work)
                stdio = pool.submit(execute, [rust, "request-stdin", "run", "pulse-4.4.0", pulse, root],
                                    work, request)
                code, observed = send("pulse-4.4.0/run", request)
                need(code == 200 and observed == stdio.result(), "local transports differ")
                ref, alt = rows(direct_ref.result()), rows(direct_alt.result())
    data = rows(observed)
    ack = "inhaler-observed" if action == SHOWCASE else "support-accepted"
    for arm, choice, ack in ((ref, "none", "no-support"), (alt, action, ack)):
        need(arm[0][:6] == ["simumonde-native-airway-support-arm-v1", "pulse-4.4.0",
                            "4.4.0", "5e29e5b", EVENT, onset]
             and bits(arm[0][6:7]) == bits((magnitude,))
             and arm[0][7:] == [str(len(grid)), choice, when, "boundary-observed-before-event"]
             and arm[-1] == ["complete", grid[-1], "event-accepted", ack], "invalid native arm")
    shared = sum(int(time) <= int(when) for time in grid)
    need(data[0] == ["simumonde-api-airway-support-comparison-v1", "pulse-4.4.0", "5e29e5b",
                     action, onset, when, str(len(grid)), str(shared), "boundary-observed-before-event",
                     "clinical-use-unsupported"], "invalid comparison contract")
    start = 2
    if action == SHOWCASE:
        need(data[2] == ["native-actuation-observed", "inhaled-training"], "no execution witness")
        start += 1
    need(len(ref) == len(alt) == len(grid) + 2 and len(data) == len(grid) + start,
         "wrong sample count")
    observed_first = None
    for boundary, actual, baseline, supported in zip(grid, data[start:], ref[1:-1], alt[1:-1]):
        need(actual[:2] == ["pair", boundary]
             and baseline[:2] == supported[:2] == ["observation", boundary]
             and bits(actual[2:3]) == bits(baseline[2:3]) == bits(supported[2:3]),
             "native clocks or requested boundaries differ")
        left, right = bits(actual[3:7]), bits(actual[7:])
        need(left == bits(baseline[3:]) and right == bits(supported[3:]), "direct native outputs differ")
        if int(boundary) <= int(when):
            need(left == right, "pre-action observations diverged")
        elif left != right and observed_first is None:
            observed_first = boundary
    need(observed_first is not None and data[1] == ["observation-difference", observed_first],
         "lack of a distinguished post-action observation")
    return {"preset": action, "shared_pre_action_rows": shared, "paired_rows": len(grid),
            "baseline_sha256": hashlib.sha256(repr([bits(r[3:]) for r in ref[1:-1]]).encode()).hexdigest(),
            "branch_sha256": hashlib.sha256(repr([bits(r[3:]) for r in alt[1:-1]]).encode()).hexdigest(),
            "first_observed_difference_ms": int(observed_first),
            "trace_sha256": hashlib.sha256(observed).hexdigest()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("pulse_probe", "pulse_data_root", "biogears_probe", "rust_probe"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--with-showcase", action="store_true")
    args = parser.parse_args()
    base = [str(x.resolve(strict=True)) for x in (args.pulse_probe, args.pulse_data_root,
                                                 args.biogears_probe, args.rust_probe)]
    result = []
    for case in CASES:
        presets = (*ACTIONS, SHOWCASE) if args.with_showcase else ACTIONS
        branches = [exercise(*base, case, action) for action in presets]
        need(len({b["baseline_sha256"] for b in branches}) == 1, "control trajectories differ")
        need(len({b["branch_sha256"] for b in branches}) == len(branches),
             "named branches are indistinguishable")
        result.extend(branches)
    print(json.dumps({"scope": "simumonde-fictional-airway-support-comparison-v1",
                      "pulse_revision": "5e29e5b", "cases": result,
                      "matching_independent_paired_rows": sum(row["paired_rows"] for row in result),
                      "http_equals_stdio": True, "pinned_training_presets_only": True,
                      "provider_defaults_only": not args.with_showcase, "care_settings": False,
                      "observed_native_showcase_actuation": args.with_showcase,
                      "efficacy_inference": False, "intrinsic_disease_progression": False,
                      "clinical_validation": False}, sort_keys=True))


if __name__ == "__main__":
    main()
