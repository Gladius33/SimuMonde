#!/usr/bin/env python3
"""Compare optional OSP and RoadRunner only on a shared inert reference equation."""
import argparse
import hashlib
import json
from pathlib import Path
import stat
import subprocess
import sys

from cross_solver_decay_contract import INTENT, MAX_INPUT, parse, require
from cross_solver_decay_verify import canonical, contrasts, verify_case
from inert_exchange import evaluate as run_road, parse as parse_road
from run_inert_decay import FIXTURE_SHA, PACKAGE_SHA256, run as run_osp

RECEIPT = "simumonde-cross-solver-inert-decay-receipt-v1"
LIMIT = 32768


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def read(path,limit):
    info=path.lstat()
    require(stat.S_ISREG(info.st_mode) and 0<info.st_size<=limit,"expected bounded local file")
    with path.open("rb") as file:
        raw=file.read(limit+1)
    require(0<len(raw)<=limit,"invalid local file length")
    return raw


def receipt(request, raw_cases):
    cases=parse(request)
    require(type(raw_cases) is list and len(raw_cases)==2,"both distinct inputs are required")
    evaluated=[]
    for case,data in zip(cases,raw_cases,strict=True):
        require(type(data) is dict and set(data)=={"case","osp","road"}
                and data["case"]==case.label,"inconsistent raw case order")
        evaluated.append(verify_case(case,data["osp"],data["road"]))
    return {"schema":RECEIPT,"intent":INTENT,"request":request.decode("ascii"),
            "request_sha256":sha(request),"providers":{"osp_archive_sha256":PACKAGE_SHA256,
                        "osp_immutable_fixture_sha256":FIXTURE_SHA,"roadrunner":"2.11.0"},
            "raw":raw_cases,"cases":evaluated,"contrast":contrasts(*evaluated),
            "authentic_native_origin_established":False,"state_coupling":False,
            "biological_model_equivalence":False,"clinical_validation":False}


def capture(request, runtime, fixture):
    observations=[]
    for case in parse(request):
        packet=run_osp(runtime,fixture,case.osp_request())
        require(packet["input_sha256"]==sha(case.osp_request()) and packet["clinical_validation"] is False
                and packet["upstream_fixture_sha256"]==FIXTURE_SHA and packet["archive_sha256"]==PACKAGE_SHA256,
                "unexpected native synthetic reference metadata")
        road=run_road(parse_road(case.road_request()))
        observations.append({"case":case.label,"osp":{k:packet[k] for k in ("times","values")},
                             "road":[list(values) for values in road]})
    return receipt(request,observations)


def verify(encoded):
    require(type(encoded) is bytes and 0<len(encoded)<=LIMIT and encoded.isascii(),"invalid numerical receipt")
    body=json.loads(encoded)
    require(type(body) is dict and type(body.get("request")) is str
            and body["request"].isascii() and body.get("schema")==RECEIPT,"unexpected numerical receipt")
    expected=receipt(body["request"].encode("ascii"),body.get("raw"))
    require(canonical(expected)==encoded,"receipt is noncanonical or derived comparison was changed")
    return expected


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    modes=parser.add_subparsers(dest="mode",required=True)
    run=modes.add_parser("capture")
    run.add_argument("--osp-runtime",required=True,type=Path)
    run.add_argument("--osp-fixture",required=True,type=Path)
    run.add_argument("request",type=Path)
    check=modes.add_parser("verify")
    check.add_argument("receipt",type=Path)
    args=parser.parse_args()
    try:
        if args.mode=="capture":
            report=capture(read(args.request,MAX_INPUT),args.osp_runtime,args.osp_fixture)
            output=canonical(report)
            require(len(output)<=LIMIT,"unexpected numerical receipt size")
        else:
            report=verify(read(args.receipt,LIMIT))
            output=canonical({"schema":RECEIPT,"verified_numeric_content":True,
                              "compared_coordinates":sum(x["compared_points"] for x in report["cases"]),
                              "native_provider_executed":False,"authentic_native_origin_established":False,
                              "clinical_validation":False})
        sys.stdout.buffer.write(output)
    except (OSError,ValueError,TypeError,KeyError,ImportError,RecursionError,subprocess.SubprocessError) as error:
        parser.exit(2,f"shared inert coordinate refused: {error}\n")


if __name__=="__main__":
    main()
