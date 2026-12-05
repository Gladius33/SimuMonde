#!/usr/bin/env python3
"""Compare input-authored mixed commands to real native study receipts."""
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


def equal_value(actual, expected):
    return actual == "-" if expected == "-" else bits([actual]) == bits([expected])


def check(native, data, bio, rust, profile, severity, program, grid):
    request = ("\n".join(("simumonde-fictional-native-timeline-v1", "\t".join(("profile", *profile)),
                          f"initial-fibrosis\t{severity}",
                          *("\t".join(("command", *c)) for c in program),
                          *(f"sample-ms\t{t}" for t in grid), ""))).encode()
    labels = ("reference", "commanded")
    with TemporaryDirectory() as work, ThreadPoolExecutor(max_workers=3) as pool:
        native_tasks = [pool.submit(execute, [native, "--fictional-native-timeline", data, *profile,
                                             severity, arm, str(len(program)),
                                             *(token for cmd in program for token in cmd), *grid], work)
                        for arm in labels]
        cli = pool.submit(execute, [rust, "request-stdin", "run", "pulse-4.4.0", native, data], work, request)
        with serve(rust, native, data, bio, work, 2, timeout=360) as send:
            ready = send("pulse-4.4.0/study-check", request)
            need(ready == (200, b"simumonde-native-study-readiness-v1\tpulse-4.4.0\tfictional-native-timeline\tfictional-native-timeline\tnative-contract-verified\tno-model-executed\n"),
                 "wrong installed contract")
            status, body = send("pulse-4.4.0/run", request)
            need(status == 200 and body == cli.result(), "different values or failed API transports")
    out = rows(body)
    need(out[0][:3] == ["simumonde-api-fictional-native-timeline-v1","pulse-4.4.0","5e29e5b"]
         and bits(out[0][3:4]) == bits([severity])
         and out[0][4:] == ["20",str(len(program)),"sample-before-command","clinical-use-unsupported"]
         and out[1] == ["reference","independent-native-no-command"]
         and out[2] == ["comparison","mixed-program-not-isolated-effect"]
         and out[3][-4:] == ["commanded-exercise:fraction","realized-work-rate:fraction-of-model-max",
                             "achieved-exercise:optional-fraction-of-command","metabolic-power:W"],
         "wrong native timeline API scope")
    layers = []
    for arm_i, arm in enumerate(labels):
        direct = rows(native_tasks[arm_i].result())
        need(direct[0][:5] == ["simumonde-native-fictional-timeline-v1","pulse-4.4.0","4.4.0","5e29e5b",arm]
             and bits(direct[0][5:6]) == bits([severity])
             and direct[0][6:] == ["20",str(len(program)),str(len(grid)),"sample-before-command"]
             and direct[-1] == ["complete",grid[-1],"sample-before-command"], "native program bound incorrectly")
        size = len(program)+len(grid)
        native_iter, api_iter = iter(direct[1:-1]), iter(out[4+arm_i*size:4+(arm_i+1)*size])
        planned = {t:(kind,value) for t,kind,value in program}
        exercise = "0"
        receipt = "reference-no-action" if arm_i == 0 else "accepted-by-model"
        saved = []
        for at in grid:
            d,a = next(native_iter),next(api_iter)
            need(len(d)==13 and len(a)==14 and d[:2]==["observation",at] and a[:3]==["observation",arm,at]
                 and bits(d[2:9])==bits(a[3:10]), "native physiological signals differ")
            commanded, actual, achieved, metabolic = a[-4:]
            need(bits([commanded,actual,metabolic]) == bits([exercise,d[9],d[10]])
                 and ((float(exercise)>0 and d[11]=="1" and equal_value(achieved,d[12]))
                      or (float(exercise)==0 and d[11]=="0" and achieved=="-")), "mislabeled workload")
            saved.append(d)
            if at in planned:
                kind,value = planned[at]
                d,a = next(native_iter),next(api_iter)
                need(len(d)==5 and len(a)==6 and d[:3]==["command",at,kind] and a[:4]==["command",arm,at,kind]
                     and equal_value(d[3],value) and equal_value(a[4],value)
                     and d[4]==receipt and a[5]==receipt, "command differs from authored timeline or was misplaced")
                if arm_i==1 and kind=="exercise-level":
                    exercise=value
        need(next(native_iter,None) is None and next(api_iter,None) is None,"extra command or native result")
        layers.append(saved)
    need(len(out)==4+2*(len(grid)+len(program)), "extra API data")
    cut = grid.index(program[0][0])+1
    ref, trial = layers
    need(all(bits(a[2:])==bits(b[2:]) for a,b in zip(ref[:cut],trial[:cut],strict=True)),
         "reference differs before first authored command")
    need(any(bits(a[3:9]) != bits(b[3:9]) for a,b in zip(ref[cut:],trial[cut:],strict=True)),
         "selected software test did not produce different modeled observations")
    return {"profile": profile[0], "rows":2*len(grid), "ordered_commands":[c[1] for c in program],
            "first_command_at_ms": int(program[0][0]), "sha256":hashlib.sha256(body).hexdigest()}


if __name__ == "__main__":
    native,data,bio,rust = (str(Path(x).resolve(strict=True)) for x in sys.argv[1:])
    a = check(native,data,bio,rust,("female","43","1.68","65"),"0.3",
              (("1000","exercise-level","0.23"),("20000","shunt-model-coefficient","0.2"),
               ("30000","fixed-virtual-support","-"),("50000","exercise-level","0"),("60000","shunt-model-coefficient","0")),
              ("0","1000","10000","20000","30000","50000","60000","90000"))
    b = check(native,data,bio,rust,("male","39","1.76","72"),"0.25",
              (("1000","shunt-model-coefficient","0.15"),("10000","exercise-level","0.19"),
               ("30000","shunt-model-coefficient","0"),("50000","exercise-level","0")),
              ("0","1000","10000","20000","30000","50000","60000","90000"))
    need(a["ordered_commands"] != b["ordered_commands"], "expected two distinct entered schedules")
    print(json.dumps({"scope":"fictional-input-authored-native-timeline", "cases":[a,b],
                      "matches_native":True,"http_equals_stdio":True,"matches_before_first_command":True,
                      "provider_owned_state":True,"isolated_intervention_inferred":False,
                      "clinical_validation":False},sort_keys=True))
