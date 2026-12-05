"""Independently verify one private mathematical reference receipt without a provider."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import re
import stat

from bridge_inert_stdio import wire_input
from private_osp_runtime import PACKAGE_SHA256, require
from run_inert_decay import BOUND, parse_request, unique

DIGEST=re.compile(r"[0-9a-f]{64}")
REVISION=re.compile(r"(?:[0-9a-f]{40}|[0-9a-f]{64})")
PRE_FLIGHT_FIELDS={"schema","revision","request_sha256","kit_sha256","runtime_sha256",
                   "program_sha256","preflight","includes_vendor_assets","clinical_validation",
                   "treatment_modeled","delivery_authorized","native_executed"}
NATIVE_FIELDS={"exact_recomputation","result_sha256","result"}


def sha(body):
    return hashlib.sha256(body).hexdigest()


def read(path,maximum):
    info=path.lstat()
    require(stat.S_ISREG(info.st_mode) and 0<info.st_size<=maximum,"expected bounded local file")
    with path.open("rb") as f:
        data=f.read(maximum+1)
    require(0<len(data)<=maximum,"input size exceeded")
    return data


def verify(receipt,request,digest,kit,revision):
    require(0<len(receipt)<=32768 and receipt.isascii() and DIGEST.fullmatch(digest)
            and DIGEST.fullmatch(kit) and REVISION.fullmatch(revision) and sha(receipt)==digest,
            "receipt does not match the independently supplied identity")
    record=json.loads(receipt,object_pairs_hook=unique)
    require(isinstance(record,dict) and set(record) in (PRE_FLIGHT_FIELDS,PRE_FLIGHT_FIELDS|NATIVE_FIELDS)
            and record["schema"]=="simumonde-osp-private-offline-report-v1"
            and record["kit_sha256"]==kit and record["revision"]==revision
            and record["request_sha256"]==sha(request) and record["preflight"]=="accepted"
            and all(record[x] is False for x in ("includes_vendor_assets","clinical_validation",
                                                 "treatment_modeled","delivery_authorized"))
            and all(DIGEST.fullmatch(record[x]) for x in ("runtime_sha256","program_sha256")),
            "invalid verified receipt scope, provenance or inputs")
    pairs=list(map(parse_request,wire_input(request)))
    report={"scope":"integrity-and-mathematical-reference-only","receipt_sha256":digest,
            "observed_native_execution":False,"clinical_validation":False,
            "provider_was_executed_by_verifier":False}
    if set(record)==PRE_FLIGHT_FIELDS:
        require(record["native_executed"] is False,"preflight cannot claim execution")
        return report|{"checks":0,"kind":"preflight-only"}
    require(record["native_executed"] is True and record["exact_recomputation"] is True,
            "native record has contradictory flags")
    body=record["result"].encode("ascii")
    require(0<len(body)<=8192 and body.endswith(b"\n") and b"\r" not in body
            and sha(body)==record["result_sha256"],"invalid or changed native result")
    lines=body[:-1].decode("ascii").split("\n")
    head="simumonde-inert-reference-result-v1\tosp-simmodel-native\t"+PACKAGE_SHA256+"\tsynthetic-mathematical-reference-only"
    require(len(lines)==24 and lines[:2]==[head,"units\tsynthetic-model-time-milli\tsynthetic-quantity"]
            and lines[-1]=="complete\t21\tnot-clinically-validated","invalid native result scope or shape")
    for i,line in enumerate(lines[2:-1]):
        name,time,before,after,change=line.split("\t")
        require(name=="sample" and time==str(i*200),"unaligned reference sample grid")
        x,y,z=map(float,(before,after,change))
        require(all(map(math.isfinite,(x,y,z))) and min(x,y)>=0 and y-x==z,
                "invalid native sample or comparison")
        for actual,(initial,k) in zip((x,y),pairs,strict=True):
            require(abs(actual-initial*math.exp(-k*i/5))<=BOUND,"sample failed independent arithmetic")
    return report|{"checks":42,"kind":"claimed-native-result","result_sha256":record["result_sha256"]}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for name in ("receipt","request"):
        parser.add_argument("--"+name,type=Path,required=True)
    for name in ("receipt-sha256","kit-sha256","expect-revision"):
        parser.add_argument("--"+name,required=True)
    args=parser.parse_args()
    try:
        result=verify(read(args.receipt,32768),read(args.request,512),args.receipt_sha256,args.kit_sha256,args.expect_revision)
    except (OSError,ValueError,TypeError,KeyError) as error:
        parser.exit(2,f"offline OSP receipt refused: {error}\n")
    print(json.dumps(result,sort_keys=True))


if __name__=="__main__":
    main()
