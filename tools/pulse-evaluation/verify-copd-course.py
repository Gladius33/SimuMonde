#!/usr/bin/env python3
"""Verify scheduled fictional COPD trajectories against direct native Pulse."""
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
from pathlib import Path
import runpy
import struct
import sys
from tempfile import TemporaryDirectory

helpers = runpy.run_path(str(Path(__file__).with_name("verify-fluid-course.py")))
serve, execute, need, rows = (helpers[k] for k in ("serve", "execute", "need", "rows"))
BOUNDARY = "sample-before-exacerbation"


def bits(values):
    return [struct.pack(">d", float(value)) for value in values]


def check(pulse, root, bio, rust, profile, initial, event, onset):
    timeline = ("0", "1000", "2000", "10000", "20000", "30000")
    fields = ("initial-bronchitis", "initial-left", "initial-right",
              "event-bronchitis", "event-left", "event-right")
    request = ("\n".join(("simumonde-fictional-experiment-v1",
                         "\t".join(("profile", *profile)), "model\tcopd-exacerbation-v1",
                         f"parameter\tat-ms\t{onset}",
                         *(f"parameter\t{k}\t{v}" for k, v in zip(fields, initial + event)),
                         *(f"sample-ms\t{t}" for t in timeline), ""))).encode("ascii")
    with TemporaryDirectory() as work, ThreadPoolExecutor(max_workers=3) as pool:
        with serve(rust, pulse, root, bio, work, 2, timeout=250) as send:
            status, declared = send("pulse-4.4.0/check", request)
            need(status == 200 and b"selected\texpiratory-resistance\tcmH2O.s/L\n" in declared,
                 "incorrect preflight")
            direct = [pool.submit(execute, [pulse, "--copd-course", root, *profile, arm,
                                            onset, *initial, *event, *timeline], work)
                      for arm in ("reference", "event")]
            cli = pool.submit(execute, [rust, "request-stdin", "run", "pulse-4.4.0", pulse, root], work, request)
            status, actual = send("pulse-4.4.0/run", request)
            need(status == 200 and actual == cli.result(), "different APIs")
    api = rows(actual)
    need(api[0] == ["simumonde-api-copd-course-v1", "pulse-4.4.0", "5e29e5b",
                    onset, "20", BOUNDARY, "clinical-use-unsupported"]
         and bits(api[1][1:4]) == bits(initial) and bits(api[2][1:4]) == bits(event)
         and api[3][-1] == "expiratory-resistance:cmH2O.s/L"
         and len(api) == 4 + 2 * len(timeline), "wrong API contract")
    parsed = []
    for i, (name, direct_name, receipt) in enumerate((
        ("reference", "reference", "reference"), ("exacerbation", "event", "applied")
    )):
        n = rows(direct[i].result())
        need(n[0][:8] == ["simumonde-native-copd-course-v1", "pulse-4.4.0", "4.4.0", "5e29e5b",
                         direct_name, onset, "20", str(len(timeline))]
             and bits(n[0][8:14]) == bits(initial+event) and n[0][14:] == [BOUNDARY]
             and n[-1] == ["complete", timeline[-1], BOUNDARY], "wrong direct trace")
        event_row = 2 + timeline.index(onset)
        need(n[event_row] == ["event", onset, receipt], "wrong onset/identity")
        branch = api[4 + i * len(timeline):4 + (i + 1) * len(timeline)]
        for t, native, received in zip(timeline, n[1:event_row] + n[event_row+1:-1], branch):
            need(len(native) == 7 and len(received) == 8
                 and native[:2] == ["observation", t] and received[:3] == ["observation", name, t]
                 and bits(native[2:]) == bits(received[3:]), "direct/API numerical mismatch")
        parsed.append(branch)
    start = timeline.index(onset) + 1
    ref, trial = parsed
    need(all(bits(a[3:]) == bits(b[3:]) for a, b in zip(ref[:start], trial[:start])),
         "unmatched observations before/witnessing event")
    need(any(bits(a[-1:]) != bits(b[-1:]) and bits(a[-2:-1]) != bits(b[-2:-1])
             for a, b in zip(ref[start:], trial[start:])), "no modeled respiratory divergence")
    return {"profile": profile[0], "onset_ms": int(onset), "matched_rows": 2 * len(timeline),
            "response_sha256": hashlib.sha256(actual).hexdigest()}


def main():
    pulse, root, bio, rust = (str(Path(x).resolve(strict=True)) for x in sys.argv[1:])
    cases = [
        check(pulse, root, bio, rust, ("female", "43", "1.68", "65"),
              ("0.1", "0.08", "0.06"), ("0.35", "0.22", "0.18"), "1000"),
        check(pulse, root, bio, rust, ("male", "39", "1.76", "72"),
              ("0.12", "0.09", "0.05"), ("0.33", "0.19", "0.24"), "2000"),
    ]
    print(json.dumps({"cases": cases, "matches_native": True, "http_equals_stdio": True,
                      "identical_pre_event": True, "native_respiratory_output_changed": True,
                      "clinical_validation": False, "scope": "fictional-triggered-copd-only"},
                     sort_keys=True))


if __name__ == "__main__":
    main()
