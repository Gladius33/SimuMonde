#!/usr/bin/env python3
"""Compare the fictional four-arm Rust study to independently launched Pulse runs."""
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


def bits(values):
    return [struct.pack(">d", float(value)) for value in values]


def check(native, data, bio, rust, profile, severity, level):
    onset, finish = "1000", "30000"
    grid = ("0", "1000", "2000", "30000", "40000", "60000")
    request = ("\n".join(("simumonde-fictional-experiment-v1", "\t".join(("profile", *profile)),
                          "model\tfibrosis-exercise-factors-v1", f"parameter\tinitial-fibrosis\t{severity}",
                          f"parameter\tonset-ms\t{onset}", f"parameter\twithdrawal-ms\t{finish}",
                          f"parameter\texercise-level\t{level}", *(f"sample-ms\t{t}" for t in grid), ""))).encode()
    groups = (("plain-rest", "0", "0"), ("plain-exercise", "0", level),
              ("fibrosis-rest", severity, "0"), ("fibrosis-exercise", severity, level))
    with TemporaryDirectory() as work, ThreadPoolExecutor(max_workers=5) as pool:
        direct = [pool.submit(execute, [native, "--fibrosis-exercise", data, *profile, condition,
                                       onset, finish, exercise, *grid], work)
                  for _, condition, exercise in groups]
        cli = pool.submit(execute, [rust, "request-stdin", "run", "pulse-4.4.0", native, data], work, request)
        with serve(rust, native, data, bio, work, 2, timeout=360) as send:
            ready = send("pulse-4.4.0/study-check", request)
            need(ready == (200, b"simumonde-native-study-readiness-v1\tpulse-4.4.0\tfibrosis-exercise\tfibrosis-exercise\tnative-contract-verified\tno-model-executed\n"), "native driver not declared")
            status, body = send("pulse-4.4.0/run", request)
            need(status == 200 and body == cli.result(), "HTTP and stdin report differ")
    buf = rows(body)
    need(buf[0][:3] == ["simumonde-api-fibrosis-exercise-v1", "pulse-4.4.0", "5e29e5b"]
         and bits(buf[0][3:4]) == bits([severity]) and buf[0][4:6] == [onset, finish]
         and bits(buf[0][6:7]) == bits([level])
         and buf[0][7:] == ["20", "sample-before-action", "clinical-use-unsupported"],
         "wrong four-arm study header")
    need(buf[1] == ["columns", "oxygen-saturation:fraction", "arterial-oxygen-partial-pressure:mmHg",
                    "venous-oxygen-partial-pressure:mmHg", "arterial-carbon-dioxide-partial-pressure:mmHg",
                    "cardiac-output:L/min", "pulmonary-ventilation:L/min"]
         and len(buf) == 2 + len(grid) * 4, "incomplete or mislabelled four-arm output")
    actual = []
    for i, (label, condition, exercise) in enumerate(groups):
        trace = rows(direct[i].result())
        need(trace[0][:2] == ["initial-model", "pulmonary-fibrosis"]
             and bits(trace[0][2:3]) == bits([condition])
             and trace[0][3:] == ["model-coefficient-not-clinical-stage"], "wrong native condition")
        facts = trace[1]
        need(facts[:6] == ["simumonde-native-fibrosis-exercise-v1", "pulse-4.4.0", "4.4.0", "5e29e5b", onset, finish]
             and bits(facts[6:7]) == bits([exercise]) and facts[7:] == ["20", str(len(grid)), "sample-before-action"],
             "wrong native exercise timing")
        actions = [r for r in trace if r[0] == "action"]
        need([r[1] for r in actions] == [onset, finish] and bits([r[2] for r in actions]) == bits([exercise,"0"])
             and [r[3] for r in actions] == (["reference", "reference"] if exercise == "0" else ["applied", "withdrawn"]),
             "wrong native action evidence")
        observations = [r for r in trace if r[0] == "observation"]
        arm = buf[2+i*len(grid):2+(i+1)*len(grid)]
        need(len(observations) == len(arm) == len(grid)
             and trace[-1] == ["complete", grid[-1], "sample-before-action"], "incomplete native sampling")
        for t, direct_row, api in zip(grid, observations, arm):
            need(len(direct_row) == 9 and len(api) == 10
                 and direct_row[:2] == ["observation", t] and api[:3] == ["observation", label, t]
                 and bits(direct_row[2:]) == bits(api[3:]), "API and native signal mismatch")
        actual.append(arm)
    need(all(bits(a[3:]) == bits(b[3:]) for i in (0, 2)
             for a, b in zip(actual[i][:2], actual[i+1][:2])), "same-condition baseline not matched")
    baseline_gap = float(actual[2][0][5]) - float(actual[0][0][5])
    deltas = [float(actual[i+1][3][-1])-float(actual[i][3][-1]) for i in (0,2)]
    need(baseline_gap != 0 and all(d != 0 for d in deltas) and deltas[0] != deltas[1],
         "no computed separation of initialization and exercise in this witness")
    return {"profile": profile[0], "rows": len(grid)*4, "sha256": hashlib.sha256(body).hexdigest(),
            "initial_arterial_oxygen_delta_mmhg": baseline_gap, "exercise_ventilation_deltas_l_per_min": deltas}


def main():
    native, data, bio, rust = (str(Path(x).resolve(strict=True)) for x in sys.argv[1:])
    cases = [check(native, data, bio, rust, ("female","43","1.68","65"), "0.3", "0.23"),
             check(native, data, bio, rust, ("male","39","1.76","72"), "0.25", "0.19")]
    print(json.dumps({"scope": "fictional-native-four-arm-fibrosis-exercise", "cases": cases,
                      "within_condition_baselines_match": True, "matches_native": True,
                      "http_equals_stdio": True, "clinical_validation": False,
                      "disease_progression_modeled": False, "treatment_modeled": False}, sort_keys=True))


if __name__ == "__main__":
    main()
