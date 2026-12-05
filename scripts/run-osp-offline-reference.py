#!/usr/bin/env python3
"""Run the trusted private OSP reference from an extracted, clean P01 installation."""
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


KIT=load_fixed("_osp_offline_kit","p01-offline-kit.py")
INSTALL=load_fixed("_osp_offline_install","install-p01-api-runtime.py")
PROVIDER_CHECK=b"simumonde-inert-reference-preflight-v1\taccepted\tsynthetic-mathematical-reference-only\tnot-executed\n"


def invoke(program,args,document,root):
    env={"PATH":"/does-not-exist","LC_ALL":"C","HOME":str(root),"TMPDIR":str(root)}
    process=subprocess.run([program,*args],input=document,capture_output=True,check=True,
                           cwd=root,env=env,timeout=45)
    KIT.require(not process.stderr and 0<len(process.stdout)<=8192,"unexpected installed worker outcome")
    return process.stdout


def run(args):
    request=KIT.read_regular(args.request,512)
    manifest,blobs=KIT.check_kit(args.kit,args.kit_sha256,args.expect_revision,with_osp=True)
    kit_runtime_sha=manifest["members"][KIT.ARCHIVE]["sha256"]
    KIT.require((args.runtime is None)==(args.upstream_fixture is None),
                "native run requires both trusted operator inputs")
    with tempfile.TemporaryDirectory(prefix="simumonde-osp-operator-") as directory:
        root=Path(directory)
        extracted=root/"kit"
        KIT.extract_fresh(extracted,blobs)
        runtime_manifest,files=INSTALL.VERIFY.verified_archive(
            extracted/KIT.ARCHIVE,kit_runtime_sha,args.expect_revision,INSTALL.VERIFY.host_libc())
        installed=root/"installed"
        INSTALL.FORMAT.write_members(installed,files,INSTALL.PACKAGE.PROGRAM)
        binary=installed/INSTALL.PACKAGE.PROGRAM
        preflight=invoke(binary,["inert-reference-check-stdin"],request,root)
        KIT.require(preflight==PROVIDER_CHECK,"installed preflight broke its bounded contract")
        metadata={"schema":"simumonde-osp-private-offline-report-v1",
                  "revision":manifest["revision"],"request_sha256":KIT.sha(request),
                  "kit_sha256":args.kit_sha256,"runtime_sha256":kit_runtime_sha,
                  "program_sha256":runtime_manifest["executable_sha256"],
                  "preflight":"accepted","includes_vendor_assets":False,
                  "clinical_validation":False,"treatment_modeled":False,
                  "delivery_authorized":False}
        if args.runtime is None:
            return metadata | {"native_executed":False}
        helper=extracted/"tools/osp-evaluation/bridge_inert_stdio.py"
        command=["inert-reference-run-stdin",Path(sys.executable).resolve(strict=True),helper,
                 args.runtime.resolve(strict=True),args.upstream_fixture.resolve(strict=True)]
        first=invoke(binary,command,request,root)
        second=invoke(binary,command,request,root)
        KIT.require(first==second,"installed native comparator did not recompute the same output")
        return metadata | {"native_executed":True,"exact_recomputation":True,
                           "result_sha256":KIT.sha(first),"result":first.decode("ascii")}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for name in ("kit","request"):
        parser.add_argument("--"+name,type=Path,required=True)
    for name in ("kit-sha256","expect-revision"):
        parser.add_argument("--"+name,required=True)
    for name in ("runtime","upstream-fixture"):
        parser.add_argument("--"+name,type=Path)
    args=parser.parse_args()
    try:
        print(json.dumps(run(args),sort_keys=True,allow_nan=False))
    except (OSError,ValueError,TypeError,KeyError,zipfile.BadZipFile,subprocess.SubprocessError) as error:
        parser.exit(2,f"private OSP kit refused: {error}\n")


if __name__=="__main__":
    main()
