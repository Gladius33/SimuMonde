#!/usr/bin/env python3
"""Verify one shared reference and ordered fictional branches against Pulse."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
from pathlib import Path
import runpy
from tempfile import TemporaryDirectory

helpers = runpy.run_path(str(Path(__file__).with_name("verify-airway-support-comparison.py")))
serve, execute, need = (helpers[name] for name in ("serve", "execute", "need"))
rows, bits = (helpers[name] for name in ("rows", "bits"))
EVENT, SHOWCASE = (helpers[name] for name in ("EVENT", "SHOWCASE"))
DEFAULT, ALTERNATE = helpers["ACTIONS"]
arms = (SHOWCASE, ALTERNATE, DEFAULT)


def exercise(pulse, root, bio, rust, case):
    profile, onset, magnitude, when, short_grid = case
    grid = (*short_grid, "60000")
    request = "\n".join(("simumonde-synthetic-airway-support-set-v1",
                         "\t".join(("profile", *profile)),
                         "\t".join(("event", EVENT, onset, magnitude)),
                         "\t".join(("support-set", when, *arms)),
                         *(f"sample\t{time}" for time in grid), "")).encode("ascii")
    with TemporaryDirectory() as work:
        with serve(rust, pulse, root, bio, work, 3, timeout=250) as send:
            code, preflight = send("pulse-4.4.0/check", request)
            need(code == 200 and b"contract-only\tnot-executed\n" in preflight
                 and b"matching-native-build-with-pinned-upstream-showcase\n" in preflight,
                 "invalid preflight")
            need(send("independent/run", request) ==
                 (422, b"simumonde-request-error-v1\tunsupported-request\n"),
                 "unrelated engine was admitted")
            with ThreadPoolExecutor(max_workers=5) as pool:
                base = [pulse, "--airway-support-comparison-arm", root, *profile,
                        EVENT, onset, magnitude]
                direct = [pool.submit(execute, [*base, arm, when, *grid], work)
                          for arm in ("none", *arms)]
                local = pool.submit(execute, [rust, "request-stdin", "run", "pulse-4.4.0",
                                             pulse, root], work, request)
                code, observed = send("pulse-4.4.0/run", request)
                need(code == 200 and observed == local.result(), "local transports differ")
                native = [rows(future.result()) for future in direct]
    data = rows(observed)
    need(data[0] == ["simumonde-api-airway-support-set-v1", "pulse-4.4.0", "5e29e5b",
                     onset, when, str(len(grid)), str(len(arms)), "boundary-observed-before-event",
                     "clinical-use-unsupported"], "invalid batch contract")
    need(len(data) == 1 + len(grid) * (1 + len(arms)) + len(arms), "invalid response size")
    cursor = 1
    reference = []
    for arm, raw in zip(("none", *arms), native):
        ack = {"none": "no-support", SHOWCASE: "inhaler-observed"}.get(arm, "support-accepted")
        need(len(raw) == len(grid) + 2 and raw[-1] == ["complete", grid[-1], "event-accepted", ack],
             "expected native completion missing")
        if arm != "none":
            descriptor = data[cursor]
            cursor += 1
        series = []
        first = None
        for index, (boundary, actual) in enumerate(zip(grid, raw[1:-1])):
            routed = data[cursor]
            cursor += 1
            need(routed[:3] == ["observation", arm, boundary]
                 and actual[:2] == ["observation", boundary] and bits(routed[3:]) == bits(actual[2:]),
                 "direct native row and API row differ")
            series.append(bits(actual[3:]))
            if arm != "none" and int(boundary) <= int(when):
                need(series[-1] == reference[index], "pre-action mismatch")
            elif arm != "none" and series[-1] != reference[index] and first is None:
                first = boundary
        if arm == "none":
            reference = series
        else:
            witness = ("native-actuation-observed" if arm == SHOWCASE else "native-action-acknowledged")
            shared = str(sum(int(t) <= int(when) for t in grid))
            need(descriptor == ["branch", arm, shared, first or "not-observed", witness],
                 "first difference or witness mismatch")
    return {"matched_rows": len(grid) * (1 + len(arms)),
            "trace_sha256": hashlib.sha256(observed).hexdigest(),
            "reference_rows": len(grid), "declared_branches": len(arms)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("pulse_probe", "pulse_data_root", "biogears_probe", "rust_probe"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    base = [str(x.resolve(strict=True)) for x in vars(args).values()]
    result = [exercise(*base, case) for case in helpers["CASES"]]
    print(json.dumps({"scope": "fictional-pinned-training-reference-only", "cases": result,
                      "matching_native": True, "http_equals_stdio": True,
                      "clinical_validation": False}, sort_keys=True))


if __name__ == "__main__":
    main()
