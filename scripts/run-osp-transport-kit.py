#!/usr/bin/env python3
"""Check or execute the optional source-only anonymous OSP transport reference kit."""
import argparse
import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import zipfile

sys.dont_write_bytecode=True


def load_fixed(name, file):
    spec=importlib.util.spec_from_file_location(name,Path(__file__).with_name(file))
    code=importlib.util.module_from_spec(spec)
    spec.loader.exec_module(code)
    return code


KIT=load_fixed("_osp_transport_kit","p01-offline-kit.py")
INSTALL=load_fixed("_osp_transport_install","install-p01-api-runtime.py")
REQUEST=b"simumonde-osp-transport-reference-request-v1\nstudy\tvendor-anonymous-pair-v1\n"
PREFLIGHT=(b"simumonde-osp-transport-preflight-v1\tanonymous-multicompartment-mathematics-only\tnot-executed\n"
           b"reference\ttwo-immutable-vendor-cases\t241\t35\n")
PROOF=b"simumonde-osp-transport-rust-proof-v1\tosp-simmodel-native\tanonymous-multicompartment-mathematics-only"


def invoke(binary, args, folder):
    env={"PATH":"/does-not-exist","LC_ALL":"C","HOME":str(folder),"TMPDIR":str(folder)}
    result=subprocess.run([binary,*args],input=REQUEST,capture_output=True,check=True,
                          cwd=folder,env=env,timeout=45)
    KIT.require(not result.stderr and 0<len(result.stdout)<=4096 and result.stdout.isascii(),
                "unexpected installed transport result")
    return result.stdout


def run(args):
    KIT.require((args.runtime is None)==(args.fixtures is None),
                "native run requires both trusted operator directories")
    manifest,blobs=KIT.check_kit(args.kit,args.kit_sha256,args.expect_revision,with_transport=True)
    kit_runtime_sha=manifest["members"][KIT.ARCHIVE]["sha256"]
    with tempfile.TemporaryDirectory(prefix="simumonde-osp-transport-kit-") as directory:
        root=Path(directory)
        extracted=root/"kit"
        KIT.extract_fresh(extracted,blobs)
        runtime_manifest,files=INSTALL.VERIFY.verified_archive(
            extracted/KIT.ARCHIVE,kit_runtime_sha,args.expect_revision,INSTALL.VERIFY.host_libc())
        installed=root/"installed"
        INSTALL.FORMAT.write_members(installed,files,INSTALL.PACKAGE.PROGRAM)
        binary=installed/INSTALL.PACKAGE.PROGRAM
        preflight=invoke(binary,["osp-transport-check-stdin"],root)
        KIT.require(preflight==PREFLIGHT,"installed transport preflight differs")
        report={"schema":"simumonde-osp-transport-private-kit-report-v1",
                "kit_sha256":args.kit_sha256,"revision":manifest["revision"],
                "runtime_sha256":kit_runtime_sha,"program_sha256":runtime_manifest["executable_sha256"],
                "preflight":"accepted","includes_vendor_assets":False,
                "clinical_validation":False,"treatment_modeled":False,"delivery_authorized":False}
        if args.runtime is None:
            return report|{"native_executed":False}
        helper=extracted/"tools/osp-evaluation/bridge_transport_stdio.py"
        command=["osp-transport-run-stdin",Path(sys.executable).resolve(strict=True),helper,
                 args.runtime.resolve(strict=True),args.fixtures.resolve(strict=True)]
        first=invoke(binary,command,root)
        second=invoke(binary,command,root)
        rows=first.splitlines()
        KIT.require(first==second and len(rows)==4 and rows[0]==PROOF
                    and rows[1]==b"verified\t2\t241\t18\t17\tdata-matches-between-immutable-cases"
                    and rows[3].endswith(b"no-patient-treatment-or-outcomes-inferred"),
                    "installed transport result did not match across native runs")
        return report|{"native_executed":True,"exact_recomputation":True,
                       "result_sha256":KIT.sha(first),"result":first.decode("ascii")}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--kit",type=Path,required=True)
    parser.add_argument("--kit-sha256",required=True)
    parser.add_argument("--expect-revision",required=True)
    parser.add_argument("--runtime",type=Path)
    parser.add_argument("--fixtures",type=Path)
    try:
        print(json.dumps(run(parser.parse_args()),sort_keys=True,allow_nan=False))
    except (OSError,ValueError,TypeError,KeyError,zipfile.BadZipFile,subprocess.SubprocessError) as error:
        parser.exit(2,f"private transport kit refused: {error}\n")


if __name__=="__main__":
    main()
