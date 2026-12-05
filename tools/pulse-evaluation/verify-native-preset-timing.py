#!/usr/bin/env python3
"""Measure initialization and model advancement on an unchanged local native job."""
import argparse
import json
import os
from pathlib import Path
import platform
import runpy
import statistics
import time
from tempfile import TemporaryDirectory

from native_timing_receipt import measure
from study_inputs import digest, require, snapshot_data

helper = runpy.run_path(str(Path(__file__).with_name("verify-cardio-renal-pulmonary.py")))
CASES, MANIFEST, stage, run = (helper[name] for name in ("CASES","MANIFEST","stage","run"))


def audit(probe, data, root, case, preset_ms):
    profile, coefficients, effort, grid = case
    argv = [data,*profile,*coefficients,*effort,preset_ms,"fixed",*grid]
    baseline = run([probe,"--cardio-renal-preset",*argv],root)
    observations = []
    for _ in range(2):
        start = time.perf_counter_ns()
        raw = run([probe,"--cardio-renal-preset-timing",*argv],root)
        end = time.perf_counter_ns()
        observations.append(measure(raw,baseline,int(grid[-1]),end-start))
    median = {key: statistics.median(row[key] for row in observations)
              for key in ("initialization_ns","advance_ns","native_total_ns","external_wall_ns")}
    return {"profile":profile[0],"observations":observations,"median_ns":median,
            "trajectory_sha256":digest(baseline),"same_trajectory_twice":True}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--probe",type=Path,required=True)
    parser.add_argument("--probe-sha256",required=True)
    parser.add_argument("--data",type=Path,required=True)
    args = parser.parse_args()
    with TemporaryDirectory(prefix="simumonde-preset-timing-") as work:
        root = Path(work)
        probe = stage(args.probe,root/"probe",args.probe_sha256)
        data = root/"assets"
        actual,_ = snapshot_data(args.data,data)
        require(actual==MANIFEST,"native asset identity was not verified")
        cases = [audit(probe,data,root,config,preset) for config,preset in zip(CASES,("4500","2000"),strict=True)]
    print(json.dumps({"scope":"local-steady-clock-native-fictional-preset-performance",
                      "probe_sha256":args.probe_sha256,"manifest_sha256":actual,
                      "architecture":platform.machine(),
                      "cpu_affinity_count":len(os.sched_getaffinity(0)) if hasattr(os,"sched_getaffinity") else None,
                      "timed_samples_per_case":2,"host_not_exclusive":True,
                      "general_performance_claim":False,"clinical_validation":False,
                      "cases":cases},sort_keys=True))


if __name__ == "__main__":
    main()
