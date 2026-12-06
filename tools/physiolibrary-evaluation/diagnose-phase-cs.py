#!/usr/bin/env python3
"""Compare uniform and reviewed fixture-specific communication schedules."""
import argparse
import csv
from hashlib import sha256
import json
from pathlib import Path
import runpy
import tempfile
import xml.etree.ElementTree as ET
import zipfile

from compare_refined_cs import FLOW_LIMIT, PRESSURE_LIMIT, case
from project_trace import MAX_CSV, MAX_LOG, MAX_XML, direct_outlet, require, write_projection

BASE=Path(__file__).resolve().parent
helpers=runpy.run_path(str(BASE/"diagnose-native.py"))
read=helpers["read"]
inspect=helpers["inspect"]
PHASE="known-periodic-boundaries"


def paired_progression(cases):
    require(type(cases) is list and 2<=len(cases)<=12,"expected two to twelve measured schedule results")
    keys=[(c["policy"],c["factor"]) for c in cases]
    require(len(keys)==len(set(keys)) and set(p for p,_ in keys)=={"uniform",PHASE},
            "expected unique cases for both communication policies")
    measured={key:c for key,c in zip(keys,cases,strict=True)}
    shared=sorted({f for p,f in keys if p==PHASE and ("uniform",f) in measured})
    require(bool(shared),"at least one matched base factor is necessary")
    uniform=sorted((c for c in cases if c["policy"]=="uniform" and c["numerical_regression_accepted"]),
                   key=lambda row:row["reported_native_calls"])
    phase=sorted((c for c in cases if c["policy"]==PHASE and c["numerical_regression_accepted"]),
                 key=lambda row:row["reported_native_calls"])
    return {
        "cases":sorted(cases,key=lambda entry:(entry["policy"],entry["factor"])),
        "matched_base_factors":shared,"smallest_passing_observed_uniform_factor":uniform[0]["factor"] if uniform else None,
        "smallest_passing_observed_phase_factor":phase[0]["factor"] if phase else None,
        "num_calls_of_lowest_cost_passing_uniform":uniform[0]["reported_native_calls"] if uniform else None,
        "num_calls_of_lowest_cost_passing_phase":phase[0]["reported_native_calls"] if phase else None,
        "ratio_of_observed_passing_call_counts":(uniform[0]["reported_native_calls"]/phase[0]["reported_native_calls"]
                                                if uniform and phase else None),
        "phase_case_met_original_regression_bounds":bool(phase),
        "original_bounds":{"pressure_Pa":PRESSURE_LIMIT,"volume_flow_m3_s":FLOW_LIMIT},
        "fixture_prior_required":True,"timing_and_call_counts_are_not_general_throughput_guarantees":True,
        "decision_diagnostic_executes_no_native_artifact":True,"clinical_validation":False,
        "state_shared_with_other_provider":False}


def run(args):
    with tempfile.TemporaryDirectory(prefix="simumonde-wind-phase-check-") as work:
        inspect(args.fmu,Path(work)/"reference.fmu",args.expect_fmu_sha256)
    direct,xml,log=((read(path,size)) for path,size in (
        (args.direct_csv,MAX_CSV),(args.direct_init,MAX_XML),(args.direct_log,MAX_LOG)))
    projected=write_projection(direct,"direct",direct_outlet(xml,log))
    require(2<=len(args.case)<=12,"expected two to twelve measured schedule pairs")
    cases=[]
    for csv_path,audit_path in args.case:
        native,audit=read(Path(csv_path),MAX_CSV),read(Path(audit_path),4096)
        cases.append(case(projected,native,audit,args.expect_fmu_sha256,with_phase=True)|{
            "observations_sha256":sha256(native).hexdigest(),"audit_sha256":sha256(audit).hexdigest()})
    return {"schema":"simumonde-windkessel-cs-phase-aware-summary-v1","expected_fmu_sha256":args.expect_fmu_sha256,
            "direct_trace_sha256":sha256(direct).hexdigest(),**paired_progression(cases)}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fmu",required=True,type=Path)
    parser.add_argument("--expect-fmu-sha256",required=True)
    parser.add_argument("--direct-csv",required=True,type=Path)
    parser.add_argument("--direct-init",required=True,type=Path)
    parser.add_argument("--direct-log",required=True,type=Path)
    parser.add_argument("--case",required=True,action="append",nargs=2,metavar=("CSV","AUDIT"))
    try:
        report=run(parser.parse_args())
        print(json.dumps(report,sort_keys=True,allow_nan=False))
        return 0 if report["phase_case_met_original_regression_bounds"] else 1
    except (OSError,ValueError,TypeError,KeyError,UnicodeError,csv.Error,ET.ParseError,zipfile.BadZipFile) as error:
        parser.exit(2,f"component phase diagnostic refused: {error}\n")


if __name__=="__main__":
    raise SystemExit(main())
