#!/usr/bin/env python3
"""Check an installed private numerical handoff, then independently reopen its field."""
import argparse
import importlib.util
import json
import math
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import zipfile

sys.dont_write_bytecode=True
OPERATOR=("field_binary","field_sha256","road_module","python_library","boundary")
PREFLIGHT=b"simumonde-unitless-ledger-preflight-v1\tunitless-math-only\t9\t8\tnot-executed\n"
RESULT=b"simumonde-unitless-ledger-result-v1\tunitless-math-only\tlibroadrunner-2.11.0\tbiofvm-1.14.2"
COMPLETE=b"complete\t9\t72\tend-credit-after-field-step-no-feedback"


def load(name,file):
    spec=importlib.util.spec_from_file_location(name,Path(__file__).with_name(file))
    code=importlib.util.module_from_spec(spec)
    spec.loader.exec_module(code)
    return code


KIT=load("_unitless_install_kit","p01-offline-kit.py")
INSTALL=load("_unitless_install_api","install-p01-api-runtime.py")


def validate(args):
    chosen=[getattr(args,key) is not None for key in OPERATOR]
    KIT.require((args.execute and all(chosen)) or (not args.execute and not any(chosen)),
                "native operation requires all explicit operator values; preflight accepts none")
    if args.execute:
        KIT.require(type(args.field_sha256) is str and KIT.DIGEST.fullmatch(args.field_sha256)
                    and type(args.boundary) is int and 1<=args.boundary<=7,
                    "invalid approved field identity or checkpoint boundary")


def invoke(argv,root,raw,limit,extra=None):
    env={"PATH":"/does-not-exist","LC_ALL":"C","HOME":str(root),"TMPDIR":str(root)}
    env.update(extra or {})
    child=subprocess.run(argv,input=raw,cwd=root,env=env,timeout=140,capture_output=True,check=True)
    KIT.require(not child.stderr and 0<len(child.stdout)<=limit and child.stdout.isascii(),
                "unexpected installed ledger execution outcome")
    return child.stdout


def compare(output, independent, request, field_digest):
    lines=output.splitlines()
    body=json.loads(independent)
    KIT.require(type(body) is dict and body.get("schema")=="simumonde-inert-field-ledger-receipt-v1"
                and body["request_sha256"]==KIT.sha(request) and body["expected_field_binary_sha256"]==field_digest
                and KIT.sha(body["field_trace"].encode("ascii"))==body["field_sha256"],
                "independent handoff does not bind this input and engine")
    checked=body["verified"]
    columns=b"columns\tboundary\tcumulative-trillionths\tsource-remaining\tfield-total\tfield-0\tfield-1\tfield-2\tfield-3\tfield-4\tfield-5\tfield-6\tfield-7"
    KIT.require(len(lines)==12 and lines[:2]==[RESULT,columns] and lines[-1]==COMPLETE
                and checked["scope"]=="unitless-cell-free-mathematics-only"
                and checked["field_values_checked"]==72 and checked["clinical_validation"] is False
                and checked["contains_cells"] is False and checked["feedback_modelled"] is False,
                "unexpected numerical proof scope")
    native=body["field_trace"].splitlines()[1:-1]
    matches=0
    maximum=0.
    for i,(row,points,source) in enumerate(zip(lines[2:-1],native,checked["rows"],strict=True)):
        kind,index,cumulative,a,total,*field=row.decode("ascii").split("\t")
        label,expected_index,expected_stock,*expected=points.split("\t")
        KIT.require(kind==label=="sample" and index==expected_index==str(i)
                    and cumulative==expected_stock==str(source["rounded_transfer_trillionths"])
                    and len(field)==len(expected)==8,"installed numerical boundaries differ")
        actual=[float(a),float(total),*map(float,field)]
        oracle=[source["source_remaining"],source["field_total"],*map(float,expected)]
        KIT.require(all(math.isfinite(x) and math.isfinite(y) and abs(x-y)<=1e-14
                        for x,y in zip(actual,oracle,strict=True)),
                    "installed and independently captured numerical values differ")
        maximum=max(maximum,*(abs(x-y) for x,y in zip(actual,oracle,strict=True)))
        matches+=8
    KIT.require(matches==72,"missing independently verified field coordinates")
    return maximum


def run(args):
    validate(args)
    manifest,blobs=KIT.check_kit(args.kit,args.kit_sha256,args.expect_revision,with_unitless_ledger=True)
    runtime_digest=manifest["members"][KIT.ARCHIVE]["sha256"]
    request=KIT.read_regular(args.request,100)
    with tempfile.TemporaryDirectory(prefix="simumonde-unitless-ledger-kit-") as directory:
        root=Path(directory)
        extracted=root/"kit"
        KIT.extract_fresh(extracted,blobs)
        runtime_manifest,files=INSTALL.VERIFY.verified_archive(
            extracted/KIT.ARCHIVE,runtime_digest,args.expect_revision,INSTALL.VERIFY.host_libc())
        installed=root/"installed"
        INSTALL.FORMAT.write_members(installed,files,INSTALL.PACKAGE.PROGRAM)
        binary=installed/INSTALL.PACKAGE.PROGRAM
        preflight=invoke([binary,"unitless-ledger-check-stdin"],root,request,4096)
        KIT.require(preflight==PREFLIGHT,"installed preflight differs")
        report={"schema":"simumonde-p01-unitless-ledger-kit-report-v1",
                "revision":manifest["revision"],"kit_sha256":args.kit_sha256,
                "runtime_sha256":runtime_digest,"program_sha256":runtime_manifest["executable_sha256"],
                "request_sha256":KIT.sha(request),"native_executed":args.execute,
                "clinical_validation":False,"delivery_authorized":False,"includes_vendor_assets":False}
        if not args.execute:
            return report
        field_bytes=KIT.read_regular(args.field_binary.resolve(strict=True),96*1024*1024)
        KIT.require(KIT.sha(field_bytes)==args.field_sha256,"wrong trusted field binary identity")
        field=root/"operator-field-probe"
        with field.open("xb") as file:
            file.write(field_bytes)
        field.chmod(0o500)
        module=args.road_module.resolve(strict=True)
        py_lib=args.python_library.resolve(strict=True)
        KIT.require(module.is_dir() and py_lib.is_dir(),"unexpected trusted source runtime path")
        python=Path(sys.executable).resolve(strict=True)
        road=extracted/"tools/roadrunner-evaluation/worker_inert_stdio.py"
        tools=extracted/"tools/physicell-evaluation"
        command=[binary,"unitless-ledger-run-stdin",python,road,module,py_lib,field]
        first=invoke(command,root,request,4096)
        second=invoke(command,root,request,4096)
        KIT.require(first==second,"installed native repetitions disagree")
        authored=root/"request.tsv"
        with authored.open("xb") as file:
            file.write(request)
        independent=invoke([python,"-B","-s",tools/"inert_field_ledger.py","capture","--field-binary",field,
                            "--expect-binary-sha256",args.field_sha256,authored],root,None,16384,
                           {"PYTHONPATH":str(module),"LD_LIBRARY_PATH":str(py_lib)})
        maximum=compare(first,independent,request,args.field_sha256)
        capture=root/"independent.json"
        with capture.open("xb") as file:
            file.write(independent)
        resume_tool=[python,"-B","-s",tools/"resume_inert_field.py"]
        checkpoint=invoke([*resume_tool,"checkpoint",capture,str(args.boundary)],root,None,2048)
        saved=root/"field.checkpoint"
        with saved.open("xb") as file:
            file.write(checkpoint)
        reopened=json.loads(invoke([*resume_tool,"resume",capture,saved,"--field-binary",field],root,None,4096))
        KIT.require(reopened["schema"]=="simumonde-inert-field-resume-result-v1" and reopened["exact_suffix"] is True
                    and reopened["boundary"]==args.boundary and reopened["matched_field_values"]==8*(9-args.boundary)
                    and reopened["field_binary_sha256"]==args.field_sha256 and reopened["native_processes"]==2
                    and reopened["source_solver_restored"] is False and reopened["clinical_validation"] is False,
                    "unexpected native field continuation evidence")
        return report|{"matched_field_values":72,"maximum_field_error":maximum,"native_install_repetitions":2,
                       "independent_result_sha256":KIT.sha(independent),"installed_result_sha256":KIT.sha(first),
                       "checkpoint_sha256":KIT.sha(checkpoint),"resume":reopened}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--kit",required=True,type=Path)
    parser.add_argument("--kit-sha256",required=True)
    parser.add_argument("--expect-revision",required=True)
    parser.add_argument("--request",required=True,type=Path)
    parser.add_argument("--execute",action="store_true")
    parser.add_argument("--field-binary",type=Path)
    parser.add_argument("--field-sha256")
    parser.add_argument("--road-module",type=Path)
    parser.add_argument("--python-library",type=Path)
    parser.add_argument("--boundary",type=int)
    parser.add_argument("--receipt",type=Path)
    try:
        args=parser.parse_args()
        KIT.require(args.receipt is None or not os.path.lexists(args.receipt),"private receipt already exists")
        report=KIT.canonical(run(args))
        if args.receipt is not None:
            KIT.publish_new(args.receipt,report)
        sys.stdout.buffer.write(report)
    except (OSError,ValueError,TypeError,KeyError,RecursionError,zipfile.BadZipFile,subprocess.SubprocessError) as error:
        parser.exit(2,f"private unitless ledger kit refused: {error}\n")


if __name__=="__main__":
    main()
