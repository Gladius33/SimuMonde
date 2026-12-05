#!/usr/bin/env python3
"""Measure a bounded cold-worker comparison, never a clinical performance benchmark."""
import argparse
import json
from pathlib import Path
import runpy
from tempfile import TemporaryDirectory
from time import perf_counter_ns

from study_inputs import digest, require, snapshot_data

reference = runpy.run_path(str(Path(__file__).with_name("verify-fictional-factorial.py")))
MANIFEST, SHUNT_CASES, stage, run, controls = (reference[k] for k in
    ("MANIFEST", "SHUNT_CASES", "stage", "run", "controls"))
MODES = {"serial": "fictional-factorial-run-stdin", "two-workers": "fictional-factorial-two-workers-stdin"}


def audit(case, profile, expected, api, probe, data, root, order):
    request = controls(case, shunt=True)[0]
    totals = {}
    outputs = {}
    for mode in order:
        start = perf_counter_ns()
        outputs[mode] = run([api,MODES[mode],probe,data], root, request, 32768)
        totals[mode] = perf_counter_ns() - start
        assets, _ = snapshot_data(data)
        require(assets==MANIFEST and not list(root.glob("simu-pulse-arm-*")),
                "worker left changed input or transient directory")
    require(outputs["serial"]==outputs["two-workers"] and digest(outputs["serial"])==expected,
            "parallel output differs from verified cold serial model")
    return {"case":profile,"order":order,"result_sha256":expected,"wall_ns":totals,
            "identical_to_independent_reference":True}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("api","probe","data"):
        parser.add_argument("--"+name,type=Path,required=True)
    for name in ("api-sha256","probe-sha256","female-result-sha256","male-result-sha256"):
        parser.add_argument("--"+name,required=True)
    args = parser.parse_args()
    with TemporaryDirectory(prefix="simumonde-factorial-cold-") as work:
        root = Path(work)
        api = stage(args.api,root/"api",args.api_sha256)
        probe = stage(args.probe,root/"probe",args.probe_sha256)
        data = root/"assets"
        actual,_ = snapshot_data(args.data,data)
        require(actual==MANIFEST,"unexpected native data manifest")
        cases = [audit(case,profile,expected,api,probe,data,root,order) for case,profile,expected,order in
                 zip(SHUNT_CASES,("female","male"),(args.female_result_sha256,args.male_result_sha256),
                     (("serial","two-workers"),("two-workers","serial")),strict=True)]
    print(json.dumps({"schema":"simumonde-native-cold-worker-measurement-v1",
                      "probe_sha256":args.probe_sha256,"api_sha256":args.api_sha256,
                      "cases":cases,"same_output":True,"fresh_native_process_per_arm":True,
                      "max_parallel_workers":2,"snapshot_reuse":False,
                      "timing_scope":"single-sample-per-mode-no-sla",
                      "clinical_validation":False},sort_keys=True))


if __name__=="__main__":
    main()
