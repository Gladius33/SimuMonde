#!/usr/bin/env python3
"""Private mathematical handoff between a local inert source and a cell-free field."""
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
from inert_field_ledger_verify import LIMIT, native_request, road_request, require, schedule, verify
from inert_exchange import evaluate, parse as parse_road

SCHEMA="simumonde-inert-field-ledger-receipt-v1"
MAX_RECEIPT=16384


def canonical(obj):
    return (json.dumps(obj,sort_keys=True,separators=(",",":"),allow_nan=False)+"\n").encode("ascii")


def receipt(request,source,field,binary_sha):
    require(type(binary_sha) is str and SHA.fullmatch(binary_sha),"expected approved binary SHA-256")
    checked=verify(request,source,field)
    ledger=native_request(schedule(request,source))
    return {"schema":SCHEMA,"biofvm_upstream_revision":REVISION,"source":"libroadrunner-2.11.0",
            "expected_field_binary_sha256":binary_sha,"request":request.decode("ascii"),
            "request_sha256":sha(request),"transfer_sha256":sha(ledger),"field_sha256":sha(field),
            "source_rows":source,"field_trace":field.decode("ascii"),"verified":checked,
            "authentic_native_origin_established":False}


def field_capture(binary,request):
    limit=shutil.which("prlimit",path=os.defpath)
    require(limit is not None,"standard Linux prlimit required for optional native reference")
    with tempfile.TemporaryDirectory(prefix="simumonde-inert-ledger-") as directory:
        root=Path(directory)
        probe=root/"field-probe"
        with probe.open("xb") as file:
            file.write(binary)
        probe.chmod(0o500)
        e={"PATH":os.defpath,"LC_ALL":"C","HOME":str(root),"TMPDIR":str(root),"OMP_NUM_THREADS":"1"}
        out,err=root/"out",root/"err"
        with out.open("xb") as stdout,err.open("xb") as stderr:
            subprocess.run([limit,"--cpu=10","--fsize="+str(LIMIT),"--",probe],
                           input=request,stdout=stdout,stderr=stderr,cwd=root,env=e,check=True,timeout=15)
        require(err.stat().st_size==0,"unexpected native diagnostic output")
        require(sha(read_regular(probe,BINARY_MAX))==sha(binary),"field executable changed")
        return read_regular(out,LIMIT)


def capture(path,expected,request):
    model=parse_road(road_request(request))  # Strict preflight before either native invocation.
    require(sys.platform=="linux" and platform.machine()=="x86_64","native proof targets Linux x86-64")
    require(type(expected) is str and SHA.fullmatch(expected),"expected trusted local binary SHA-256")
    probe=read_regular(path.resolve(strict=True),BINARY_MAX,expected)
    attempts=[]
    for _ in range(2):
        source=[list(row) for row in evaluate(model)]
        transfer=native_request(schedule(request,source))
        field=field_capture(probe,transfer)
        attempts.append(canonical(receipt(request,source,field,expected)))
    require(attempts[0]==attempts[1],"native repeats do not agree exactly")
    return attempts[0]


def check(raw):
    require(type(raw) is bytes and 0<len(raw)<=MAX_RECEIPT and raw.isascii(),"invalid numerical receipt")
    body=json.loads(raw)
    require(type(body) is dict and body.get("schema")==SCHEMA and type(body.get("request")) is str
            and type(body.get("field_trace")) is str and body["request"].isascii() and body["field_trace"].isascii(),
            "invalid private receipt shape")
    result=receipt(body["request"].encode("ascii"),body.get("source_rows"),
                   body["field_trace"].encode("ascii"),body.get("expected_field_binary_sha256"))
    require(canonical(result)==raw,"noncanonical or altered mathematical receipt")
    return result


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    modes=parser.add_subparsers(dest="action",required=True)
    take=modes.add_parser("capture")
    take.add_argument("--field-binary",required=True,type=Path)
    take.add_argument("--expect-binary-sha256",required=True)
    take.add_argument("request",type=Path)
    receive=modes.add_parser("verify")
    receive.add_argument("receipt",type=Path)
    args=parser.parse_args()
    try:
        if args.action=="capture":
            report=capture(args.field_binary,args.expect_binary_sha256,read_regular(args.request,100))
        else:
            body=check(read_regular(args.receipt,MAX_RECEIPT))
            report=canonical({"schema":SCHEMA,"verified_numeric_content":True,
                              "boundaries":body["verified"]["boundaries_checked"],
                              "native_executed":False,"authentic_native_origin_established":False,
                              "clinical_validation":False})
        sys.stdout.buffer.write(report)
    except (OSError,ValueError,TypeError,KeyError,RecursionError,ImportError,subprocess.SubprocessError) as error:
        parser.exit(2,f"unitless field ledger refused: {error}\n")


if __name__=="__main__":
    main()
