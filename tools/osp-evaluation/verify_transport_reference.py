"""Capture or verify the fixed upstream OSP case-study reference, without clinical claims."""
import argparse
import base64
import binascii
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile

from private_osp_runtime import PACKAGE_SHA256, LIBRARIES, require
from transport_reference import (FIXTURES, UPSTREAM_REVISION, WIRE_LIMIT, canonical,
                                 collect_native, evaluate, sha, unique_object, verified_bytes)

RECEIPT_LIMIT = 1024 * 1024
SCHEMA = "simumonde-osp-private-transport-receipt-v1"
INTENT = "anonymous-multicompartment-mathematics-only"
SHA = re.compile(r"[0-9a-f]{64}")
LAYOUT = {"revision":UPSTREAM_REVISION, "archive_sha256":PACKAGE_SHA256,
          "libraries_sha256":LIBRARIES,"fixture_sha256":{k:v[1] for k,v in FIXTURES.items()}}


def encoded(trace):
    return base64.b64encode(trace).decode("ascii")


def receipt_from_outputs(outputs):
    require(set(outputs)==set(FIXTURES),"the two immutable cases are required")
    first, second = (outputs[k] for k in FIXTURES)
    result = evaluate(first)
    require(evaluate(second)==result and second==first,"native variants do not produce identical traces")
    return canonical({"schema":SCHEMA,"scope":INTENT,"source":LAYOUT,
                      "trace_sha256":sha(first),"trace_base64":encoded(first)})


def verify_receipt(body):
    require(isinstance(body,bytes) and 0 < len(body) <= RECEIPT_LIMIT and body.isascii(),
            "invalid private transport receipt size")
    try:
        box=json.loads(body,object_pairs_hook=unique_object)
    except RecursionError as error:
        raise ValueError("invalid private transport receipt nesting") from error
    require(isinstance(box,dict) and set(box)=={"schema","scope","source","trace_sha256","trace_base64"}
            and box["schema"]==SCHEMA and box["scope"]==INTENT and box["source"]==LAYOUT
            and canonical(box)==body, "unexpected transport receipt contract")
    blob=box["trace_base64"]
    require(isinstance(blob,str) and 0 < len(blob) <= 4*((WIRE_LIMIT+2)//3),"invalid trace encoding")
    raw=base64.b64decode(blob,validate=True)
    require(encoded(raw)==blob and sha(raw)==box["trace_sha256"],"native trace digest mismatch")
    return evaluate(raw)


def no_clobber(path, body):
    require(not os.path.lexists(path),"transport receipt destination already exists")
    temp=None
    try:
        with tempfile.NamedTemporaryFile(dir=path.parent,delete=False) as handle:
            temp=Path(handle.name)
            handle.write(body)
            handle.flush()
            os.fsync(handle.fileno())
        os.link(temp,path)
    finally:
        if temp is not None:
            temp.unlink(missing_ok=True)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action",choices=("capture","verify","recompute"))
    parser.add_argument("receipt",type=Path)
    parser.add_argument("--receipt-sha256")
    parser.add_argument("--runtime",type=Path)
    parser.add_argument("--fixtures",type=Path)
    a=parser.parse_args()
    try:
        need_runtime=a.action!="verify"
        require(bool(a.runtime)==need_runtime and bool(a.fixtures)==need_runtime,
                "capture/recompute alone use the privately supplied runtime and fixtures")
        if a.action=="capture":
            require(a.receipt_sha256 is None and not os.path.lexists(a.receipt),
                    "capture requires a new receipt path")
            body=receipt_from_outputs(collect_native(a.runtime,a.fixtures))
            result=verify_receipt(body)
            no_clobber(a.receipt,body)
        else:
            require(isinstance(a.receipt_sha256,str) and SHA.fullmatch(a.receipt_sha256),
                    "reading requires an independently supplied receipt digest")
            body=verified_bytes(a.receipt,RECEIPT_LIMIT,a.receipt_sha256)
            result=verify_receipt(body)
            if a.action=="recompute":
                actual=receipt_from_outputs(collect_native(a.runtime,a.fixtures))
                require(actual==body,"native transport receipt did not reproduce byte-for-byte")
        print(canonical(dict(result,operation=a.action,scope=INTENT,provider="osp-simmodel-native",
                             receipt_sha256=sha(body),native_solver_executed=need_runtime,
                             clinical_validation=False,treatment_modeled=False,
                             distribution_authorized=False)).decode("ascii").strip())
    except (OSError,ValueError,TypeError,binascii.Error,subprocess.SubprocessError) as error:
        parser.exit(2,f"transport reference refused: {error}\n")


if __name__=="__main__":
    main()
