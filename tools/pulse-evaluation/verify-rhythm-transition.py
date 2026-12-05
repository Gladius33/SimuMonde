#!/usr/bin/env python3
"""Prove command/readback separation in two fictional Pulse scenarios."""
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
CATEGORIES = ("normal-sinus", "sinus-bradycardia", "sinus-tachycardia", "other-model-category")


def numbers(values):
    return [struct.pack(">d", float(value)) for value in values]


def check(native, data, bio, rust, profile, onset, reset):
    grid = ("0", onset, "60000", "120000", reset, str(int(reset) + 10000), "240000", "390000")
    request = ("\n".join(("simumonde-fictional-experiment-v1", "\t".join(("profile", *profile)),
                          "model\tsinus-rhythm-transition-v1", f"parameter\tonset-ms\t{onset}",
                          f"parameter\treset-ms\t{reset}", *(f"sample-ms\t{t}" for t in grid), ""))).encode()
    with TemporaryDirectory() as work, ThreadPoolExecutor(max_workers=3) as pool:
        native_tasks = [pool.submit(execute, [native, "--sinus-rhythm-transition", data, *profile,
                                             onset, reset, level, *grid], work)
                        for level in ("0", "0.5")]
        cli = pool.submit(execute, [rust, "request-stdin", "run", "pulse-4.4.0", native, data], work, request)
        with serve(rust, native, data, bio, work, 2, timeout=360) as send:
            ready = send("pulse-4.4.0/study-check", request)
            need(ready == (200, b"simumonde-native-study-readiness-v1\tpulse-4.4.0\tsinus-rhythm-transition\tsinus-rhythm-transition\tnative-contract-verified\tno-model-executed\n"),
                 "wrong installed contract")
            status, body = send("pulse-4.4.0/run", request)
            need(status == 200 and body == cli.result(), "different values or failed API transports")
    out = rows(body)
    need(out[0] == ["simumonde-api-sinus-rhythm-transition-v1", "pulse-4.4.0", "5e29e5b", onset, reset,
                    "20", "sample-before-action", "clinical-use-unsupported"]
         and out[1] == ["commands", onset, "sinus-tachycardia", reset, "normal-sinus", "no-ecg-or-treatment"]
         and out[2] == ["columns", "oxygen-saturation:fraction", "heart-rate:1/min",
                        "mean-arterial-pressure:mmHg", "cardiac-output:L/min", "central-venous-pressure:mmHg",
                        "stroke-volume:mL", "reported-rhythm:model-category"]
         and len(out) == 3 + 2 * len(grid), "missing timeline, typed readbacks or scope")
    observations = []
    for i, (arm, level) in enumerate((("reference", "0"), ("transition", "0.5"))):
        direct = rows(native_tasks[i].result())
        need(direct[0] == ["simumonde-native-sinus-rhythm-transition-v1", "pulse-4.4.0", "4.4.0", "5e29e5b",
                           onset, reset, level, "20", str(len(grid)), "sample-before-action"]
             and direct[-1] == ["complete", grid[-1], "sample-before-action"], "native scenario not bound")
        need([r for r in direct if r[0] == "action"] ==
             [["action", onset, level, "reference" if i == 0 else "applied"],
              ["action", reset, "0", "reference" if i == 0 else "withdrawn"]], "fixed model commands differed")
        samples = [r for r in direct if r[0] == "observation"]
        for t, d, a in zip(grid, samples, out[3+i*len(grid):3+(i+1)*len(grid)], strict=True):
            need(len(d) == 10 and len(a) == 11 and d[:2] == ["observation", t] and a[:3] == ["observation", arm, t]
                 and numbers(d[2:-1]) == numbers(a[3:-1])
                 and CATEGORIES[int(d[-1])] == a[-1], "API is not the native readback")
        observations.append(samples)
    ref, trial = observations
    need(all(numbers(a[2:]) == numbers(b[2:]) for a,b in zip(ref[:2], trial[:2], strict=True)),
         "unmatched reference before the transition")
    need(ref[4][-1] == "0" and trial[4][-1] == "2" and trial[5][-1] == "2" and trial[6][-1] == "0",
         "this scenario did not show an observed transition, delayed response to reset, and later observed normal rhythm")
    need(float(trial[4][4]) != float(ref[4][4]) and float(trial[4][8]) != float(ref[4][8]),
         "native rhythm readback did not produce different HR and stroke-volume observations")
    return {"profile": profile[0], "rows": len(grid)*2, "sha256": hashlib.sha256(body).hexdigest(),
            "at_reset_before_command": {"reference_bpm": float(ref[4][4]), "transition_bpm": float(trial[4][4])},
            "still_reports_tachycardia_at": int(grid[5]), "reports_normal_sinus_at": int(grid[6])}


if __name__ == "__main__":
    native, data, bio, rust = (str(Path(x).resolve(strict=True)) for x in sys.argv[1:])
    cases = [check(native, data, bio, rust, ("female","43","1.68","65"), "30000", "150000"),
             check(native, data, bio, rust, ("male","39","1.76","72"), "25000", "145000")]
    print(json.dumps({"scope": "fictional-native-sinus-rhythm-transition", "cases": cases,
                      "matches_native": True, "http_equals_stdio": True, "same_precommand_baselines": True,
                      "command_separate_from_reported_rhythm": True, "clinical_validation": False,
                      "ecg_modeled": False, "treatment_modeled": False}, sort_keys=True))
