#!/usr/bin/env python3
"""Verify an installed inert-equation comparison against a second local invocation."""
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
SCOPE=b"shared-inert-coordinate-only-no-model-or-state-coupling"
PREFLIGHT=b"simumonde-cross-inert-preflight-v1\t"+SCOPE+b"\tnot-executed\t42\n"
RESULT=b"simumonde-cross-inert-result-v1\t"+SCOPE+b"\tospsuite-12.4.5\tlibroadrunner-2.11.0"
COMPLETE=b"complete\t42\tno-receiver-mapping-no-state-coupling-no-clinical-validation"
PROVIDERS=("osp_runtime","osp_fixture","road_module","python_library")


def load_fixed(name, file):
    spec=importlib.util.spec_from_file_location(name,Path(__file__).with_name(file))
    code=importlib.util.module_from_spec(spec)
    spec.loader.exec_module(code)
    return code


KIT=load_fixed("_local_cross_inert_kit","p01-offline-kit.py")
INSTALL=load_fixed("_local_cross_inert_install","install-p01-api-runtime.py")


def validate_configuration(args):
    supplied=[getattr(args,key) is not None for key in PROVIDERS]
    KIT.require((args.execute and all(supplied)) or (not args.execute and not any(supplied)),
                "native execution requires all operator paths; preflight accepts none")


def checked_paths(args):
    paths=[getattr(args,key).resolve(strict=True) for key in PROVIDERS]
    osp_runtime,osp_fixture,road_module,python_library=paths
    KIT.require(osp_runtime.is_dir() and osp_fixture.is_file() and road_module.is_dir()
                and python_library.is_dir(),"unexpected trusted operator path types")
    return paths


def run_command(command,root,raw,limit,extra=None):
    env={"PATH":"/does-not-exist","LC_ALL":"C","HOME":str(root),"TMPDIR":str(root)}
    env.update(extra or {})
    process=subprocess.run(command,input=raw,capture_output=True,check=True,cwd=root,
                           env=env,timeout=140)
    KIT.require(not process.stderr and 0<len(process.stdout)<=limit and process.stdout.isascii(),
                "unexpected installed cross-inert outcome")
    return process.stdout


def compare_reference(native, independent, request):
    rows=native.splitlines()
    ref=json.loads(independent)
    KIT.require(type(ref) is dict and ref.get("intent")==SCOPE.decode("ascii")
                and ref.get("request_sha256")==KIT.sha(request) and ref.get("clinical_validation") is False
                and ref.get("state_coupling") is False and ref.get("biological_model_equivalence") is False,
                "reference does not match the installed inert scope and input")
    cases=ref["cases"]
    KIT.require(len(rows)==24 and rows[0]==RESULT and rows[-1]==COMPLETE
                and rows[1]==b"columns\tcoordinate-milli-dimensionless\tosp-reference\troad-reference\tanalytic-reference\tosp-alternative\troad-alternative\tanalytic-alternative"
                and len(cases)==2 and all(len(c["rows"])==21 for c in cases),
                "failed to account for all dimensionless coordinates")
    maximum=0.
    for i,raw in enumerate(rows[2:-1]):
        mark,stamp,*fields=raw.split(b"\t")
        KIT.require(mark==b"sample" and stamp==str(i*200).encode("ascii") and len(fields)==6,
                    "installed comparison grid differs")
        for arm,case in enumerate(cases):
            expected=case["rows"][i]
            KIT.require(expected["coordinate_milli"]==i*200,"reference comparison grid differs")
            for j,name in enumerate(("osp_fraction","roadrunner_fraction","analytic_fraction")):
                actual,oracle=float(fields[arm*3+j]),expected[name]
                KIT.require(math.isfinite(actual) and type(oracle) in (float,int) and math.isfinite(oracle)
                            and abs(actual-oracle)<=1e-14,"installed and independent rows disagree")
                maximum=max(maximum,abs(actual-oracle))
    return maximum


def run(args):
    validate_configuration(args)
    manifest,blobs=KIT.check_kit(args.kit,args.kit_sha256,args.expect_revision,with_cross_inert=True)
    kit_runtime_sha=manifest["members"][KIT.ARCHIVE]["sha256"]
    request=KIT.read_regular(args.request,256)
    operator=checked_paths(args) if args.execute else None
    with tempfile.TemporaryDirectory(prefix="simumonde-cross-inert-kit-") as directory:
        root=Path(directory)
        extracted=root/"kit"
        KIT.extract_fresh(extracted,blobs)
        runtime_manifest,files=INSTALL.VERIFY.verified_archive(
            extracted/KIT.ARCHIVE,kit_runtime_sha,args.expect_revision,INSTALL.VERIFY.host_libc())
        installed=root/"installed"
        INSTALL.FORMAT.write_members(installed,files,INSTALL.PACKAGE.PROGRAM)
        binary=installed/INSTALL.PACKAGE.PROGRAM
        preflight=run_command([binary,"cross-inert-check-stdin"],root,request,8192)
        KIT.require(preflight==PREFLIGHT,"installed preflight differs")
        report={"schema":"simumonde-p01-cross-inert-private-kit-report-v1",
                "revision":manifest["revision"],"kit_sha256":args.kit_sha256,
                "runtime_sha256":kit_runtime_sha,"program_sha256":runtime_manifest["executable_sha256"],
                "request_sha256":KIT.sha(request),"native_executed":args.execute,
                "includes_vendor_assets":False,"state_coupling":False,
                "clinical_validation":False,"delivery_authorized":False}
        if operator is None:
            return report
        osp_runtime,osp_fixture,road_module,python_library=operator
        python=Path(sys.executable).resolve(strict=True)
        osp=extracted/"tools/osp-evaluation"
        road=extracted/"tools/roadrunner-evaluation"
        command=[binary,"cross-inert-run-stdin",python,osp/"bridge_inert_stdio.py",osp_runtime,osp_fixture,
                 python,road/"worker_inert_stdio.py",road_module,python_library]
        first=run_command(command,root,request,8192)
        second=run_command(command,root,request,8192)
        KIT.require(first==second,"installed native repetitions disagree")
        authored=root/"request.tsv"
        with authored.open("xb") as file:
            file.write(request)
        independent=run_command([python,"-B","-s",osp/"cross_solver_decay.py","capture","--osp-runtime",
                                 osp_runtime,"--osp-fixture",osp_fixture,authored],root,None,32768,
                                {"PYTHONPATH":str(road_module),"LD_LIBRARY_PATH":str(python_library)})
        error=compare_reference(first,independent,request)
        return report|{"compared_coordinates":42,"verified_repeated_installed_runs":2,
                       "maximum_error":error,"result_sha256":KIT.sha(first),
                       "independent_result_sha256":KIT.sha(independent)}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--kit",required=True,type=Path)
    parser.add_argument("--kit-sha256",required=True)
    parser.add_argument("--expect-revision",required=True)
    parser.add_argument("--request",required=True,type=Path)
    parser.add_argument("--execute",action="store_true")
    for flag in PROVIDERS:
        parser.add_argument("--"+flag.replace("_","-"),type=Path)
    parser.add_argument("--receipt",type=Path)
    try:
        args=parser.parse_args()
        KIT.require(args.receipt is None or not os.path.lexists(args.receipt),"private receipt already exists")
        report=KIT.canonical(run(args))
        if args.receipt is not None:
            KIT.publish_new(args.receipt,report)
        sys.stdout.buffer.write(report)
    except (OSError,ValueError,TypeError,KeyError,RecursionError,zipfile.BadZipFile,subprocess.SubprocessError) as error:
        parser.exit(2,f"private cross-inert kit refused: {error}\n")


if __name__=="__main__":
    main()
