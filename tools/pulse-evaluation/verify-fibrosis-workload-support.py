#!/usr/bin/env python3
"""Compare independently initialized Pulse exercise arms with and without a fixed action."""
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


def check(native, data, bio, rust, profile, severity, command, start, support, stop):
    grid = ("0", start, "10000", support, "30000", stop, "70000", "90000")
    labels = ("exercise-only", "fixed-virtual-support")
    request = ("\n".join(("simumonde-fictional-experiment-v1", "\t".join(("profile", *profile)),
                          "model\tfibrosis-workload-support-v1", f"parameter\tinitial-fibrosis\t{severity}",
                          f"parameter\tonset-ms\t{start}", f"parameter\tsupport-ms\t{support}",
                          f"parameter\twithdrawal-ms\t{stop}", f"parameter\texercise-level\t{command}",
                          *(f"sample-ms\t{t}" for t in grid), ""))).encode()
    with TemporaryDirectory() as work, ThreadPoolExecutor(max_workers=3) as pool:
        native_tasks = [pool.submit(execute, [native, "--fibrosis-workload-support", data, *profile,
                                             severity, start, support, stop, arm, command, *grid], work)
                        for arm in labels]
        cli = pool.submit(execute, [rust, "request-stdin", "run", "pulse-4.4.0", native, data], work, request)
        with serve(rust, native, data, bio, work, 2, timeout=360) as send:
            ready = send("pulse-4.4.0/study-check", request)
            need(ready == (200, b"simumonde-native-study-readiness-v1\tpulse-4.4.0\tfibrosis-workload-support\tfibrosis-workload-support\tnative-contract-verified\tno-model-executed\n"),
                 "wrong installed contract")
            status, body = send("pulse-4.4.0/run", request)
            need(status == 200 and body == cli.result(), "different values or failed API transports")
    out = rows(body)
    need(out[0][:3] == ["simumonde-api-fibrosis-workload-support-v1", "pulse-4.4.0", "5e29e5b"]
         and bits(out[0][3:4]) == bits([severity]) and out[0][4:7] == [start, support, stop]
         and bits(out[0][7:8]) == bits([command])
         and out[0][8:] == ["20", "sample-before-action", "clinical-use-unsupported"]
         and out[1] == ["reference", "independent-same-exercise-no-support"]
         and out[2] == ["exercise-withdrawal", "does-not-withdraw-support"]
         and out[3] == ["external-cohort-comparison", "not-qualified", "external-mechanical-workload-not-established"]
         and out[4][-4:] == ["commanded-exercise:fraction", "realized-work-rate:fraction-of-model-max",
                             "achieved-exercise:optional-fraction-of-command", "metabolic-power:W"]
         and len(out) == 5 + 2 * len(grid), "missing monitored workload or scope")
    observations = []
    for i, arm in enumerate(labels):
        direct = rows(native_tasks[i].result())
        receipts = [r for r in direct if r[0] == "command"]
        need(receipts == [["command",start,"exercise-start"],
                          ["command",support,"no-support-command" if i == 0 else "fixed-virtual-support-accepted"],
                          ["command",stop,"exercise-withdrawn"]], "same exercise and separate fixed support commands not verified")
        need(direct[0][:5] == ["simumonde-native-fibrosis-workload-support-v1","pulse-4.4.0","4.4.0","5e29e5b",arm]
             and bits(direct[0][5:6]) == bits([severity])
             and direct[0][6:9] == [start,support,stop]
             and bits(direct[0][9:10]) == bits([command])
             and direct[0][10:] == ["20",str(len(grid)),"sample-before-action"]
             and direct[-1] == ["complete",grid[-1],"sample-before-action","no-support" if i == 0 else "support-not-withdrawn"],
             "native simulation scope or boundaries differ")
        samples = [r for r in direct if r[0] == "observation"]
        for t,d,a in zip(grid,samples,out[5+i*len(grid):5+(i+1)*len(grid)],strict=True):
            need(len(d) == 13 and len(a) == 14 and d[:2] == ["observation",t]
                 and a[:3] == ["observation",arm,t] and bits(d[2:9]) == bits(a[3:10]), "native readbacks differ")
            commanded, actual, achieved, metabolic = a[-4:]
            active = int(start) < int(t) <= int(stop)
            need(bits([commanded,actual,metabolic]) == bits([command if active else "0",d[9],d[10]])
                 and ((active and d[11] == "1" and bits([achieved]) == bits([d[12]]))
                      or (not active and d[11] == "0" and achieved == "-")), "realized workload was not transmitted faithfully")
        observations.append(samples)
    ref, trial = observations
    cut = grid.index(support)
    need(all(bits(a[2:]) == bits(b[2:]) for a,b in zip(ref[:cut+1],trial[:cut+1],strict=True)),
         "prefix does not match before support introduction")
    need(any(bits(a[4:5]) != bits(b[4:5]) for t,a,b in zip(grid,ref,trial,strict=True) if int(support) < int(t) <= int(stop)),
         "arterial oxygen observation did not differ under selected fictitious matching protocol")
    need(all(bits(a[9:10]) == bits(b[9:10]) for a,b in zip(ref,trial,strict=True)),
         "realized work differs for this selected matched-exercise witness")
    return {"profile": profile[0], "rows": 2*len(grid), "sha256": hashlib.sha256(body).hexdigest(),
            "before_withdrawal": {"at_ms": int(stop), "reference_arterial_oxygen_mmhg": float(ref[5][4]),
                                  "support_arterial_oxygen_mmhg": float(trial[5][4]),
                                  "realized_fraction_of_model_max": float(trial[5][9])}}


if __name__ == "__main__":
    native,data,bio,rust = (str(Path(x).resolve(strict=True)) for x in sys.argv[1:])
    cases = [check(native,data,bio,rust,("female","43","1.68","65"),"0.3","0.23","1000","20000","50000"),
             check(native,data,bio,rust,("male","39","1.76","72"),"0.25","0.19","2000","21000","51000")]
    print(json.dumps({"scope": "fictional-native-fixed-support-during-exercise", "cases": cases,
                      "matches_native": True, "http_equals_stdio": True, "same_pre_support_prefix": True,
                      "same_realized_work_on_samples": True, "external_cohort_qualified": False,
                      "clinical_validation": False, "efficacy_inferred": False}, sort_keys=True))
