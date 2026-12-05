#!/usr/bin/env python3
"""Compare each fictional support arm with a direct Pulse run, without efficacy claims."""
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
PRESETS = ("no-support", "pulse-default-virtual-support-v1", "pulse-showcase-inhaled-training-v1")
RECEIPTS = ("no-support", "oxygen-action-accepted", "inhaler-observed")
BOUNDARY = "sample-before-support"


def bits(values):
    return [struct.pack(">d", float(value)) for value in values]


def inputs(profile, severity, onset, grid):
    return ("\n".join(("simumonde-fictional-experiment-v1", "\t".join(("profile", *profile)),
                       "model\tfibrosis-support-study-v1", f"parameter\tinitial-fibrosis\t{severity}",
                       f"parameter\tsupport-ms\t{onset}",
                       *(f"sample-ms\t{t}" for t in grid), ""))).encode()


def check(native, no_clip, data, bio, rust, profile, severity, onset):
    grid = ("0", "1000", "2000", "10000", "30000", "60000")
    request = inputs(profile, severity, onset, grid)
    with TemporaryDirectory() as work, ThreadPoolExecutor(max_workers=4) as pool:
        missing = execute([rust, "study-check-stdin", "pulse-4.4.0", no_clip, data], work, request)
        need(missing.endswith(b"\tfibrosis-support\tfibrosis-support\tnative-showcase-unavailable\tno-model-executed\n"),
             "missing pinned fixture did not prevent launch")
        direct = [pool.submit(execute, [native, "--fibrosis-support", data, *profile, severity, arm, onset, *grid], work)
                  for arm in PRESETS]
        via_cli = pool.submit(execute, [rust, "request-stdin", "run", "pulse-4.4.0", native, data], work, request)
        with serve(rust, native, data, bio, work, 2, timeout=360) as send:
            ready = send("pulse-4.4.0/study-check", request)
            need(ready == (200, b"simumonde-native-study-readiness-v1\tpulse-4.4.0\tfibrosis-support\tfibrosis-support\tnative-contract-verified\tno-model-executed\n"), "native driver not declared")
            status, body = send("pulse-4.4.0/run", request)
            need(status == 200 and body == via_cli.result(), "HTTP and stdin report differ")
    buf = rows(body)
    need(buf[0][:3] == ["simumonde-api-fibrosis-support-v1", "pulse-4.4.0", "5e29e5b"]
         and bits(buf[0][3:4]) == bits([severity]) and buf[0][4:] == [onset, "20", BOUNDARY, "clinical-use-unsupported"],
         "wrong support study header")
    need(buf[1][1:] == ["oxygen-saturation:fraction", "arterial-oxygen-partial-pressure:mmHg",
                        "venous-oxygen-partial-pressure:mmHg", "arterial-carbon-dioxide-partial-pressure:mmHg",
                        "cardiac-output:L/min", "pulmonary-ventilation:L/min"]
         and len(buf) == 2 + (len(grid)+1)*3, "missing or mislabelled signals")
    actual = []
    for i, (preset, receipt) in enumerate(zip(PRESETS, RECEIPTS)):
        trace = rows(direct[i].result())
        need(trace[0][:4] == ["simumonde-native-fibrosis-support-v1", "pulse-4.4.0", "4.4.0", "5e29e5b"]
             and bits(trace[0][4:5]) == bits([severity])
             and trace[0][5:] == [preset, onset, "20", str(len(grid)), BOUNDARY], "wrong native arm identity")
        need([r for r in trace if r[0] == "support"] == [["support", onset, preset]]
             and trace[-1] == ["complete", grid[-1], BOUNDARY, receipt], "action not witnessed")
        start = 2+i*(len(grid)+1)
        need(buf[start] == ["arm", preset, receipt], "missing API receipt")
        obs = [r for r in trace if r[0] == "observation"]
        arm = buf[start+1:start+1+len(grid)]
        need(len(obs) == len(arm) == len(grid), "missing observations")
        for t, direct_row, api in zip(grid, obs, arm):
            need(len(direct_row) == 9 and len(api) == 10 and direct_row[:2] == ["observation", t]
                 and api[:3] == ["observation", preset, t]
                 and bits(direct_row[2:]) == bits(api[3:]), "API and native signals differ")
        actual.append([bits(r[3:]) for r in arm])
    end = grid.index(onset)+1
    need(actual[0][:end] == actual[1][:end] == actual[2][:end], "baseline not matched")
    need(len({repr(x[end:]) for x in actual}) == 3, "no distinct model observations for the two actions")
    return {"profile": profile[0], "rows": len(grid)*3, "sha256": hashlib.sha256(body).hexdigest()}


def main():
    native, no_clip, data, bio, rust = (str(Path(x).resolve(strict=True)) for x in sys.argv[1:])
    cases = [check(native, no_clip, data, bio, rust, ("female","43","1.68","65"), "0.3", "1000"),
             check(native, no_clip, data, bio, rust, ("male","39","1.76","72"), "0.25", "2000")]
    print(json.dumps({"scope": "fictional-native-fixed-fibrosis-support", "cases": cases,
                      "matching_pre_action": True, "matches_native": True, "different_action_observations": True,
                      "http_equals_stdio": True, "missing_showcase_refused": True,
                      "clinical_validation": False, "efficacy_inferred": False}, sort_keys=True))


if __name__ == "__main__":
    main()
