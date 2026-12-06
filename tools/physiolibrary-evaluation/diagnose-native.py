#!/usr/bin/env python3
"""Compare artifacts of one fixed nonclinical OpenModelica / FMI numerical reference."""
import argparse
import csv
from hashlib import sha256
import json
from pathlib import Path
import runpy
import stat
import tempfile
import xml.etree.ElementTree as ET
import zipfile

from diagnose_projection import diagnose, STEP_TO_ROWS
from project_trace import MAX_CSV, MAX_LOG, MAX_XML, direct_outlet, require, write_projection

BASE=Path(__file__).resolve().parent
inspect=runpy.run_path(str(BASE/"run-component.py"))["copy_and_inspect"]


def read(path,maximum):
    info=path.lstat()
    require(stat.S_ISREG(info.st_mode) and 0<info.st_size<=maximum,"expected bounded local reference artifact")
    with path.open("rb") as stream:
        raw=stream.read(maximum+1)
    require(len(raw)==info.st_size and 0<len(raw)<=maximum,"unexpected reference artifact length")
    return raw


def run(args):
    with tempfile.TemporaryDirectory(prefix="simumonde-wind-inspection-") as work:
        inspect(args.fmu,Path(work)/"reference.fmu",args.expect_fmu_sha256)
    direct,xml,log=((read(path,size)) for path,size in (
        (args.direct_csv,MAX_CSV),(args.direct_init,MAX_XML),(args.direct_log,MAX_LOG)))
    outlet=direct_outlet(xml,log)
    projected=write_projection(direct,"direct",outlet)
    cases={}
    require(len(args.communication_csv)<=len(STEP_TO_ROWS),"unexpected number of fixed comparisons")
    for step,filename in args.communication_csv:
        require(step in STEP_TO_ROWS and step not in cases,"duplicate or unsupported communication step")
        native=read(Path(filename),MAX_CSV)
        run=diagnose(projected,write_projection(native,"fmi2-cs"),step)
        cases[step]=run|{"native_fmi_raw_sha256":sha256(native).hexdigest()}
    return {"schema":"simumonde-windkessel-native-portability-diagnostic-v1",
            "expected_fmu_sha256":args.expect_fmu_sha256,
            "direct_artifact_shas":{"trace":sha256(direct).hexdigest(),
                                    "compiler_metadata":sha256(xml).hexdigest(),
                                    "runtime_outlet_log":sha256(log).hexdigest()},
            "checked_fixed_outlet_Pa":float(outlet),"cases":cases,
            "numerical_regression_accepted":bool(cases) and all(v["numerical_regression_accepted"] for v in cases.values()),
            "native_executed_by_diagnostic":False,"authentic_native_origin_established":False,
            "clinical_validation":False}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fmu",required=True,type=Path)
    parser.add_argument("--expect-fmu-sha256",required=True)
    parser.add_argument("--direct-csv",required=True,type=Path)
    parser.add_argument("--direct-init",required=True,type=Path)
    parser.add_argument("--direct-log",required=True,type=Path)
    parser.add_argument("--communication-csv",required=True,nargs=2,action="append",metavar=("STEP","CSV"))
    try:
        report=run(parser.parse_args())
        print(json.dumps(report,sort_keys=True,allow_nan=False))
        return 0 if report["numerical_regression_accepted"] else 1
    except (OSError,ValueError,TypeError,KeyError,UnicodeError,csv.Error,ET.ParseError,zipfile.BadZipFile) as error:
        parser.exit(2,f"component diagnostic refused: {error}\n")


if __name__=="__main__":
    raise SystemExit(main())
