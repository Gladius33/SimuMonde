#!/usr/bin/env python3
"""Capture or recheck an optional native, cell-free BioFVM numerical reference."""
import argparse
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import tempfile

from fixture_runtime import BINARY_MAX, REVISION, SHA, read_regular, sha
from scalar_diffusion_verify import MAX_WIRE, parse, require, verify
import scalar_refinement_verify as refinement

RECEIPT="simumonde-biofvm-scalar-receipt-v1"
REFINEMENT_RECEIPT="simumonde-biofvm-scalar-refinement-receipt-v1"
LIMIT=12288


def canonical(obj):
    return (json.dumps(obj,sort_keys=True,separators=(",",":"),allow_nan=False)+"\n").encode("ascii")


def reference_for(request):
    if request.split(b"\n",1)[0]==refinement.SCHEMA:
        return refinement.parse,refinement.verify,refinement.MAX_WIRE,REFINEMENT_RECEIPT
    return parse,verify,MAX_WIRE,RECEIPT


def receipt(request,trace,binary_sha):
    require(type(binary_sha) is str and SHA.fullmatch(binary_sha),"expected approved binary SHA-256")
    _,verify_trace,_,schema = reference_for(request)
    checked=verify_trace(request,trace)
    return {"schema":schema,"upstream_reference_revision":REVISION,
            "binary_sha256":binary_sha,"request_sha256":sha(request),"trace_sha256":sha(trace),
            "request":request.decode("ascii"),"trace":trace.decode("ascii"),
            "numeric_comparison":checked,"authentic_native_origin_established":False}


def capture(path,expected,request):
    parse_input,_,wire_limit,_ = reference_for(request)
    parse_input(request)
    require(sys.platform=="linux" and platform.machine()=="x86_64","tested native platform is Linux x86-64 only")
    require(type(expected) is str and SHA.fullmatch(expected),"expected trusted local binary SHA-256")
    exe=read_regular(path.resolve(strict=True),BINARY_MAX,expected)
    limit=shutil.which("prlimit",path=os.defpath)
    require(limit is not None,"standard Linux prlimit required for optional native reference")
    with tempfile.TemporaryDirectory(prefix="simumonde-biofvm-scalar-") as work:
        root=Path(work)
        program=root/"scalar-probe"
        with program.open("xb") as file:
            file.write(exe)
        program.chmod(0o500)
        rows=[]
        env={"PATH":os.defpath,"LC_ALL":"C","HOME":str(root),"TMPDIR":str(root),"OMP_NUM_THREADS":"1"}
        for k in (1,2):
            out,err=root/f"out{k}",root/f"err{k}"
            with out.open("xb") as output,err.open("xb") as errors:
                subprocess.run([limit,"--cpu=10","--fsize="+str(wire_limit),"--",program],
                               input=request,stdout=output,stderr=errors,cwd=root,env=env,timeout=15,check=True)
            require(err.stat().st_size==0,"unexpected native diagnostic output")
            rows.append(read_regular(out,wire_limit))
        require(rows[0]==rows[1],"native repeats do not agree exactly")
        require(sha(read_regular(program,BINARY_MAX))==expected,"native entrypoint was changed")
        return receipt(request,rows[0],expected)


def check(encoded):
    require(type(encoded) is bytes and 0<len(encoded)<=LIMIT and encoded.isascii(),"invalid numerical receipt")
    parsed=json.loads(encoded)
    require(type(parsed) is dict and parsed.get("schema") in (RECEIPT,REFINEMENT_RECEIPT) and type(parsed.get("request")) is str
            and type(parsed.get("trace")) is str and parsed["trace"].isascii() and parsed["request"].isascii(),
            "invalid receipt fields")
    expected=receipt(parsed["request"].encode("ascii"),parsed["trace"].encode("ascii"),parsed.get("binary_sha256"))
    require(canonical(expected)==encoded,"noncanonical or altered numerical receipt")
    return expected


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    modes=parser.add_subparsers(dest="action",required=True)
    take=modes.add_parser("capture")
    take.add_argument("--binary",required=True,type=Path)
    take.add_argument("--expect-binary-sha256",required=True)
    take.add_argument("request",type=Path)
    receive=modes.add_parser("verify")
    receive.add_argument("receipt",type=Path)
    args=parser.parse_args()
    try:
        if args.action=="capture":
            report=capture(args.binary,args.expect_binary_sha256,read_regular(args.request,100))
        else:
            body=check(read_regular(args.receipt,LIMIT))
            report={"schema":body["schema"],"verified_numeric_content":True,"native_executed":False,
                    "authentic_native_origin_established":False,"clinical_validation":False,
                    "compared_values":body["numeric_comparison"]["compared_values"]}
        sys.stdout.buffer.write(canonical(report))
    except (OSError,ValueError,TypeError,KeyError,RecursionError,subprocess.SubprocessError) as error:
        parser.exit(2,f"cell-free scalar reference refused: {error}\n")


if __name__=="__main__":
    main()
