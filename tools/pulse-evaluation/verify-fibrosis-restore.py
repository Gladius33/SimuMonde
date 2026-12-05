#!/usr/bin/env python3
"""Compare the audit to independently calculated differences from native streams."""
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
from pathlib import Path
import runpy
import struct
import subprocess
import sys
from tempfile import TemporaryDirectory

helpers = runpy.run_path(str(Path(__file__).with_name("verify-fluid-course.py")))
serve, execute, need, rows = (helpers[k] for k in ("serve", "execute", "need", "rows"))
PRESET = "pulse-default-virtual-support-v1"
CHANNELS = (("native-clock", "s"), ("oxygen-saturation", "fraction"),
            ("arterial-oxygen-partial-pressure", "mmHg"), ("venous-oxygen-partial-pressure", "mmHg"),
            ("arterial-carbon-dioxide-partial-pressure", "mmHg"), ("cardiac-output", "L/min"),
            ("pulmonary-ventilation", "L/min"))


def bits(value):
    return struct.pack(">d", float(value))


def split_native_workers(native, data, profile, fibrosis, onset, cut, grid, work):
    args = [data, *profile, fibrosis, PRESET, onset, cut, *grid]
    with subprocess.Popen([native, "--fibrosis-support-capture-worker", *args], cwd=work,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE) as capture:
        raw, err = capture.communicate(timeout=140)
        capture_pid = capture.pid
        need(capture.returncode == 0 and not err, "native capture worker failed")
    header, payload = raw.split(b"\n", 1)
    label, report_bytes, state_bytes = header.split(b"\t")
    report_bytes, state_bytes = int(report_bytes), int(state_bytes)
    need(label == b"simumonde-native-fibrosis-capture-frame-v1"
         and 0 < report_bytes <= 16384 and 0 < state_bytes <= 8388608
         and len(payload) == report_bytes + state_bytes, "invalid native frame")
    original, state = payload[:report_bytes], payload[report_bytes:]
    with subprocess.Popen([native, "--fibrosis-support-resume-worker", *args], cwd=work,
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as resume:
        output, err = resume.communicate(input=state, timeout=140)
        need(resume.returncode == 0 and not err and resume.pid != capture_pid,
             "state did not cross a fresh native process")
    baseline, continuation = rows(original), rows(output)
    need(continuation[0] == ["simumonde-native-fibrosis-resume-v1", "pulse-4.4.0", "4.4.0", "5e29e5b",
                              cut, "20", str(state_bytes)]
         and continuation[-1] == ["complete", grid[-1]], "native resume timeline not bound")
    baseline[0][0] = "simumonde-native-fibrosis-support-restore-v1"
    baseline[0].append(cut)
    samples = {r[1]: r for r in continuation[1:-1]}
    need(len(samples) == len(continuation) - 2, "duplicate native resume sample")
    combined = []
    for line in baseline:
        combined.append(line)
        if line[0] != "observation":
            continue
        if line[1] == cut:
            combined.append(["checkpoint", cut, str(state_bytes)])
        if line[1] in samples:
            combined.append(samples.pop(line[1]))
    need(not samples and state not in original + output, "unrelated sample or leaked binary state")
    return ("\n".join("\t".join(line) for line in combined) + "\n").encode()


def check(native, data, bio, rust, profile, fibrosis, onset, cut, process_mode=False):
    grid = ("0", "1000", "2000", "10000", "20000", "30000", "60000")
    suffix = grid[grid.index(cut):]
    model = "fibrosis-process-restore-audit-v1" if process_mode else "fibrosis-support-restore-audit-v1"
    driver = "fibrosis-process-restore" if process_mode else "fibrosis-support-restore"
    scope = "private-native-process-pipe" if process_mode else "native-memory-only"
    schema = "simumonde-api-fibrosis-process-restore-v1" if process_mode else "simumonde-api-fibrosis-support-restore-v1"
    req = ("\n".join(("simumonde-fictional-experiment-v1","\t".join(("profile",*profile)),
                      f"model\t{model}", f"parameter\tinitial-fibrosis\t{fibrosis}",
                      f"parameter\tsupport-ms\t{onset}",f"parameter\tcheckpoint-ms\t{cut}",
                      *(f"sample-ms\t{t}" for t in grid),""))).encode()
    with TemporaryDirectory() as work, ThreadPoolExecutor(max_workers=2) as pool:
        if process_mode:
            direct = pool.submit(split_native_workers,native,data,profile,fibrosis,onset,cut,grid,work)
        else:
            direct = pool.submit(execute, [native,"--fibrosis-support-restore",data,*profile,fibrosis,PRESET,onset,cut,*grid],work)
        via_cli = pool.submit(execute, [rust,"request-stdin","run","pulse-4.4.0",native,data],work,req)
        with serve(rust,native,data,bio,work,2,timeout=240) as send:
            ready = send("pulse-4.4.0/study-check",req)
            need(ready == (200,f"simumonde-native-study-readiness-v1\tpulse-4.4.0\t{driver}\t{driver}\tnative-contract-verified\tno-model-executed\n".encode()),
                 "restore audit driver not verified")
            status, body = send("pulse-4.4.0/run",req)
            need(status == 200 and body == via_cli.result(),"HTTP and stdin report differ")
    trace = rows(direct.result())
    need(trace[0][:4] == ["simumonde-native-fibrosis-support-restore-v1","pulse-4.4.0","4.4.0","5e29e5b"]
         and bits(trace[0][4]) == bits(fibrosis) and trace[0][5:] == [PRESET,onset,"20",str(len(grid)),"sample-before-support",cut],
         "wrong native restore contract")
    need([r for r in trace if r[0] == "support"] == [["support",onset,PRESET]]
         and trace[-1] == ["complete",grid[-1],"sample-before-support","oxygen-action-accepted"],
         "native action acceptance missing")
    [checkpoint] = [r for r in trace if r[0] == "checkpoint"]
    need(checkpoint[:2] == ["checkpoint",cut] and 0 < int(checkpoint[2]) <= 8388608,"missing actual snapshot")
    original = [row for row in trace if row[0] == "observation"]
    restored = [row for row in trace if row[0] == "restored"]
    need([x[1] for x in original] == list(grid) and [x[1] for x in restored] == list(suffix),"bad restore grid")
    original = original[grid.index(cut):]
    result = rows(body)
    need(result[0][:3] == [schema,"pulse-4.4.0","5e29e5b"]
         and bits(result[0][3]) == bits(fibrosis) and result[0][4:] == [onset,cut,"20","clinical-use-unsupported"]
         and result[1] == ["checkpoint",cut,checkpoint[2],scope]
         and result[2] == ["comparison","continuous-versus-restored","no-tolerance-or-equivalence-assumed"],
         "audit must not imply restore equivalence")
    maxima, first = {}, {}
    for i, (name, unit) in enumerate(CHANNELS):
        pairs = [(r[i+2],s[i+2]) for r,s in zip(original,restored)]
        diffs = [(t,abs(float(a)-float(b))) for t,(a,b) in zip(suffix,pairs) if bits(a) != bits(b)]
        maximum = max((value for _,value in diffs),default=0.0)
        first_ms = diffs[0][0] if diffs else "-"
        row = result[3+i]
        need(row[:3] == ["difference",name,unit] and bits(row[3]) == bits(maximum) and row[4:] == [first_ms],
             "reported deviation differs from independent calculation")
        maxima[name], first[name] = maximum, first_ms
    body_rows = result[3+len(CHANNELS):]
    need(len(body_rows) == 2*len(suffix),"missing comparison pairs")
    for j, t in enumerate(suffix):
        for i, (arm, observed) in enumerate((("continuous",original[j]),("restored",restored[j]))):
            api = body_rows[2*j+i]
            need(len(api) == 10 and api[:3] == ["observation",arm,t]
                 and list(map(bits,api[3:])) == list(map(bits,observed[2:])), "audit and native pair mismatch")
    return {"profile":profile[0],"observed_pairs":len(suffix),"snapshot_bytes":int(checkpoint[2]),
            "sha256":hashlib.sha256(body).hexdigest(),"max_absolute_by_signal":maxima,
            "first_difference_ms_by_signal":first}


def main():
    process_mode = len(sys.argv) > 1 and sys.argv[1] == "--separate-processes"
    native,data,bio,rust = (str(Path(x).resolve(strict=True)) for x in sys.argv[(2 if process_mode else 1):])
    cases = [check(native,data,bio,rust,("female","43","1.68","65"),"0.3","1000","10000",process_mode),
             check(native,data,bio,rust,("male","39","1.76","72"),"0.25","2000","20000",process_mode)]
    print(json.dumps({"scope": "fictional-fibrosis-process-restore-audit" if process_mode else "fictional-fibrosis-live-restore-audit",
                      **({"independent_native_processes": True, "state_exported": False} if process_mode else {}), "cases":cases,
                      "matches_native":True,"http_equals_stdio":True,"independent_deviation_check":True,
                      "tolerance_assigned":False,"exact_replay_guaranteed":False,"clinical_validation":False},sort_keys=True))


if __name__ == "__main__":
    main()
