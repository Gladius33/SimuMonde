#!/usr/bin/env python3
"""Compare bounded native co-simulation refinements on one fixed nonclinical grid."""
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


def progression(cases):
    require(type(cases) is list and 2<=len(cases)<=7,"refinement analysis needs two to seven observed factors")
    ordered=sorted(cases,key=lambda entry:entry["factor"])
    factors=[c["factor"] for c in ordered]
    require(len(factors)==len(set(factors)),"duplicate native refinement factors")
    accepted=[c["factor"] for c in ordered if c["numerical_regression_accepted"] is True]
    return {"cases":ordered,"accepted_factors":accepted,"smallest_passing_observed_factor":min(accepted,default=None),
            "numerical_regression_accepted_at_some_measured_factor":bool(accepted),
            "tested_cost_is_not_a_throughput_promise":True,
            "original_bounds":{"pressure_Pa":PRESSURE_LIMIT,"volume_flow_m3_s":FLOW_LIMIT},
            "native_executed_by_diagnostic":False,"authentic_native_origin_established":False,
            "clinical_validation":False}


def run(args):
    with tempfile.TemporaryDirectory(prefix="simumonde-wind-refine-check-") as work:
        inspect(args.fmu,Path(work)/"reference.fmu",args.expect_fmu_sha256)
    direct,xml,log=((read(path,size)) for path,size in (
        (args.direct_csv,MAX_CSV),(args.direct_init,MAX_XML),(args.direct_log,MAX_LOG)))
    projected=write_projection(direct,"direct",direct_outlet(xml,log))
    require(2<=len(args.case)<=7,"refinement analysis needs two to seven measured pairs")
    cases=[]
    for csv_path,audit_path in args.case:
        native,audit=read(Path(csv_path),MAX_CSV),read(Path(audit_path),4096)
        cases.append(case(projected,native,audit,args.expect_fmu_sha256)|{
            "observations_sha256":sha256(native).hexdigest(),"audit_sha256":sha256(audit).hexdigest()})
    return {"schema":"simumonde-windkessel-cs-refinement-summary-v1","expected_fmu_sha256":args.expect_fmu_sha256,
            "direct_trace_sha256":sha256(direct).hexdigest(),**progression(cases)}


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
        return 0 if report["numerical_regression_accepted_at_some_measured_factor"] else 1
    except (OSError,ValueError,TypeError,KeyError,UnicodeError,csv.Error,ET.ParseError,zipfile.BadZipFile) as error:
        parser.exit(2,f"component refinement diagnostic refused: {error}\n")


if __name__=="__main__":
    raise SystemExit(main())
