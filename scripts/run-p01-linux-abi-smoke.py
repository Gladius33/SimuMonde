#!/usr/bin/env python3
"""Exercise the fixed fictional P01 case with an isolated, pinned GNU userspace library set."""
import argparse
import importlib.util
import json
from pathlib import Path
import re
import shlex
import subprocess
import sys
import tempfile

from p01_linux_elf_abi import EXPECTED_LOADER, require

HERE=Path(__file__).resolve().parent
sys.path.insert(0,str(HERE.parent/"tools/pulse-evaluation"))
from study_inputs import snapshot_data

spec=importlib.util.spec_from_file_location("_p01_abi_audit",HERE/"check-p01-linux-abi.py")
abi=importlib.util.module_from_spec(spec)
spec.loader.exec_module(abi)
FICTIONAL_REQUEST=b"""simumonde-fictional-experiment-v1
profile\tfemale\t43\t1.68\t65
model\tpulmonary-shunt-support-factors-v1
parameter\tshunt-withdrawal-ms\t50000
parameter\tinitial-fibrosis\t0.19
parameter\tshunt-model-coefficient\t0.29
parameter\tsupport-ms\t18000
parameter\tshunt-onset-ms\t2000
sample-ms\t0
sample-ms\t2000
sample-ms\t12000
sample-ms\t18000
sample-ms\t30000
sample-ms\t50000
sample-ms\t65000
sample-ms\t90000
"""
SCOPE="isolated-gnu-userland-libraries-on-host-kernel"
PROVIDER="pulse-4.4.0"


def mapped_objects(output, libraries):
    """Report only objects actually resolved under the private library root."""
    result=set()
    for line in output.decode("ascii").splitlines():
        if re.fullmatch(r"\s*linux-vdso\.so\.1 +\(0x[0-9a-f]+\)\s*",line):
            continue
        found=re.fullmatch(r"\s*(.+?)\s+=>\s+(.+?)\s+\(0x[0-9a-f]+\)\s*",line)
        require(found is not None,"unexpected dynamic loader report")
        logical=Path(found[1]).name
        actual=Path(found[2]).resolve(strict=True)
        require(logical in abi.DYNAMIC_OBJECTS and logical not in result
                and actual==libraries/logical,"loader mapped a library outside the isolated set")
        result.add(logical)
    require({"libc.so.6",EXPECTED_LOADER}<=result,"incomplete dynamic loader report")
    return sorted(result)


def run_command(cmd, env, root, request=None):
    child=subprocess.run(cmd,cwd=root,env=env,input=request,
                         capture_output=True,timeout=390,check=True)
    require(not child.stderr and 0<len(child.stdout)<=32768,"unexpected smoke-test response")
    return child.stdout


def exercise(args,pair,deps):
    with tempfile.TemporaryDirectory(prefix="simumonde-p01-userland-") as directory:
        root=Path(directory)
        paths,libraries=abi.stage(root,pair,deps)
        abi.validate_runtime(paths,libraries)
        loader=libraries/EXPECTED_LOADER
        driver=[loader,"--inhibit-cache","--library-path",libraries]
        env={"PATH":"/does-not-exist","LC_ALL":"C","HOME":str(root),"TMPDIR":str(root)}
        mapped={name:mapped_objects(run_command([*driver,"--list",path],env,root),libraries)
                for name,path in paths.items()}
        probe=root/"operator-probe"
        # This shell only invokes the staged fixed loader with fixed arguments.
        probe.write_text("#!/bin/sh\nexec "+shlex.join(map(str,[*driver,paths["probe"]]))+' "$@"\n',encoding="ascii")
        probe.chmod(0o500)
        assets=root/"data"
        manifest,number=snapshot_data(args.data_root,assets)
        require(manifest==args.data_sha256,"wrong technical asset manifest")
        before=run_command([*driver,paths["api"],"request-stdin","check",PROVIDER],env,root,FICTIONAL_REQUEST)
        require(before.startswith(b"simumonde-request-check-v1\tpulse-4.4.0\tfictional-shunt-factorial\tcontract-only\tnot-executed\n"),
                "unexpected fixed-case preflight")
        ready=run_command([*driver,paths["api"],"study-check-stdin",PROVIDER,probe,assets],env,root,FICTIONAL_REQUEST)
        require(ready.endswith(b"\tfictional-native-timeline\tnative-contract-verified\tno-model-executed\n"),
                "isolated native probe did not advertise the required feature")
        observed=run_command([*driver,paths["api"],"request-stdin","run",PROVIDER,probe,assets],env,root,FICTIONAL_REQUEST)
        require(observed.startswith(b"simumonde-shunt-factorial-result-v1\tpulse-4.4.0\t")
                and sum(line.startswith(b"observed\t") for line in observed.splitlines())==56
                and observed.endswith(b"complete\t8\tno-patient-treatment-or-outcomes-inferred\n")
                and abi.sha(observed)==args.expected_result_sha256,
                "isolated GNU library run did not reproduce the trusted fictional result")
        require(snapshot_data(assets)==(manifest,number),"isolated provider data changed during execution")
    return {"schema":"simumonde-p01-linux-userland-smoke-v1","scope":SCOPE,"libraries_loaded":mapped,
            "library_manifest_sha256":args.manifest_sha256,"data_manifest_sha256":manifest,
            "targets_sha256":{name:abi.sha(raw) for name,raw in pair.items()},
            "fictional_result_sha256":abi.sha(observed),"request_sha256":abi.sha(FICTIONAL_REQUEST),
            "observation_rows":56,"same_result_as_external_reference":True,
            "tested_full_operating_system":False,"includes_vendor_assets":False,
            "clinical_validation":False,"treatment_modeled":False}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    abi.arguments(parser)
    parser.add_argument("--data-root",type=Path,required=True)
    parser.add_argument("--data-sha256",required=True)
    parser.add_argument("--expected-result-sha256",required=True)
    args=parser.parse_args()
    try:
        require(all(abi.SHA.fullmatch(x) for x in (args.data_sha256,args.expected_result_sha256)),
                "expected independent reference and manifest digests")
        pair,deps=abi.bundle(args)
        result=exercise(args,pair,deps)
        print(json.dumps(result,sort_keys=True,allow_nan=False))
    except (OSError,ValueError,TypeError,KeyError,subprocess.SubprocessError) as error:
        parser.exit(2,f"private GNU compatibility run refused: {error}\n")


if __name__=="__main__":
    main()
