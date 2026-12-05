#!/usr/bin/env python3
"""Check realized workload via independent native processes, stdin and HTTP."""
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
from pathlib import Path
import runpy
import sys
from tempfile import TemporaryDirectory

helpers = runpy.run_path(str(Path(__file__).with_name("verify-fibrosis-exercise.py")))
serve, execute, need, rows, bits = (
    helpers[k] for k in ("serve", "execute", "need", "rows", "bits")
)
REFUSAL = ["external-cohort-comparison", "not-qualified", "external-mechanical-workload-not-established"]
GRID = ("0", "1000", "2000", "30000", "40000", "60000")


def check(native, data, bio, rust, profile, severity, command):
    onset, finish = "1000", "30000"
    request = ("\n".join(("simumonde-fictional-experiment-v1", "\t".join(("profile", *profile)),
                          "model\tfibrosis-exercise-workload-v1", f"parameter\tinitial-fibrosis\t{severity}",
                          f"parameter\tonset-ms\t{onset}", f"parameter\twithdrawal-ms\t{finish}",
                          f"parameter\texercise-level\t{command}", *(f"sample-ms\t{t}" for t in GRID), ""))).encode()
    groups = (("plain-rest", "0", "0"), ("plain-exercise", "0", command),
              ("fibrosis-rest", severity, "0"), ("fibrosis-exercise", severity, command))
    with TemporaryDirectory() as work, ThreadPoolExecutor(max_workers=5) as pool:
        native_tasks = [pool.submit(execute, [native, "--fibrosis-workload", data, *profile, condition,
                                             onset, finish, level, *GRID], work)
                        for _, condition, level in groups]
        cli = pool.submit(execute, [rust, "request-stdin", "run", "pulse-4.4.0", native, data], work, request)
        with serve(rust, native, data, bio, work, 2, timeout=360) as send:
            ready = send("pulse-4.4.0/study-check", request)
            need(ready == (200, b"simumonde-native-study-readiness-v1\tpulse-4.4.0\tfibrosis-workload\tfibrosis-workload\tnative-contract-verified\tno-model-executed\n"),
                 "workload driver not declared")
            status, body = send("pulse-4.4.0/run", request)
            need(status == 200 and body == cli.result(), "HTTP and stdin report differ")
    buf = rows(body)
    need(buf[0][:3] == ["simumonde-api-fibrosis-workload-v1", "pulse-4.4.0", "5e29e5b"]
         and bits(buf[0][3:4]) == bits([severity]) and buf[0][4:6] == [onset, finish]
         and bits(buf[0][6:7]) == bits([command]) and buf[0][7:] == ["20", "sample-before-action", "clinical-use-unsupported"],
         "wrong workload study header")
    need(buf[1][-4:] == ["commanded-exercise:fraction", "realized-work-rate:fraction-of-model-max",
                         "achieved-exercise:optional-fraction-of-command", "metabolic-power:W"]
         and buf[2] == REFUSAL and len(buf) == 3 + 4 * len(GRID),
         "missing comparison refusal or incompatible units")
    observations = []
    for i, (label, condition, level) in enumerate(groups):
        trace = rows(native_tasks[i].result())
        metadata = trace[1]
        need(trace[0][:2] == ["initial-model", "pulmonary-fibrosis"] and bits(trace[0][2:3]) == bits([condition])
             and metadata[:6] == ["simumonde-native-fibrosis-workload-v1", "pulse-4.4.0", "4.4.0", "5e29e5b", onset, finish]
             and bits(metadata[6:7]) == bits([level]) and metadata[7:] == ["20", str(len(GRID)), "sample-before-action"]
             and trace[-1] == ["complete", GRID[-1], "sample-before-action"], "native transcript mismatch")
        actions = [r for r in trace if r[0] == "action"]
        need([r[1] for r in actions] == [onset, finish] and bits([r[2] for r in actions]) == bits([level, "0"])
             and [r[3] for r in actions] == (["reference"] * 2 if level == "0" else ["applied", "withdrawn"]),
             "causal native action mismatch")
        direct = [r for r in trace if r[0] == "observation"]
        arm = buf[3+i*len(GRID):3+(i+1)*len(GRID)]
        need(len(direct) == len(GRID), "missing native sample")
        for t, d, a in zip(GRID, direct, arm):
            need(len(d) == 13 and len(a) == 14 and d[:2] == ["observation", t]
                 and a[:3] == ["observation", label, t] and bits(d[2:9]) == bits(a[3:10]),
                 "native physiological channels differ")
            in_window = int(onset) < int(t) <= int(finish) and level != "0"
            cmd, realized, achieved, metabolic = a[-4:]
            need(bits([cmd, realized, metabolic]) == bits([level if in_window else "0", d[9], d[10]])
                 and float(metabolic) > 0, "workload not faithfully transmitted")
            if in_window:
                ratio = float(realized) / float(cmd)
                need(d[11] == "1" and bits([achieved]) == bits([d[12]])
                     and abs(float(achieved) - min(1.0, ratio)) <= 1e-14, "achieved fraction is not that of the command")
            else:
                need(d[11:13] == ["0", "0"] and achieved == "-" and float(realized) == 0,
                     "inactive command incorrectly reported as a measured achievement")
        observations.append(arm)
    need(all(bits(a[3:12]) == bits(b[3:12]) and a[-2:] == b[-2:]
             for i in (0, 2) for a,b in zip(observations[i][:2], observations[i+1][:2])),
         "within-condition baseline not matched")
    need(all(float(observations[i+1][3][-1]) > float(observations[i][3][-1]) for i in (0, 2)),
         "no higher metabolic power in exercised arms in this witness")
    return {"profile": profile[0], "rows": 4 * len(GRID), "sha256": hashlib.sha256(body).hexdigest(),
            "at_withdrawal": [{"arm": observations[i][3][1], "command": float(observations[i][3][-4]),
                              "realized": float(observations[i][3][-3]), "metabolic_power_w": float(observations[i][3][-1])}
                             for i in (1, 3)]}


if __name__ == "__main__":
    native, data, bio, rust = (str(Path(x).resolve(strict=True)) for x in sys.argv[1:])
    cases = [check(native, data, bio, rust, ("female","43","1.68","65"), "0.3", "0.23"),
             check(native, data, bio, rust, ("male","39","1.76","72"), "0.25", "0.19")]
    print(json.dumps({"scope": "fictional-native-four-arm-fibrosis-workload", "cases": cases,
                      "matches_native": True, "http_equals_stdio": True, "external_cohort_refused": True,
                      "clinical_validation": False, "external_mechanical_wattage_inferred": False}, sort_keys=True))
