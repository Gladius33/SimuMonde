"""Private native helper for Rust's strict inert-reference protocol."""
import argparse
import json
from pathlib import Path
import re
import subprocess
import sys

from compare_inert_decay import compare
from private_osp_runtime import PACKAGE_SHA256, require
from run_inert_decay import SCHEMA, parse_request

WIRE_BYTES = 512
DECIMAL = re.compile(rb"[+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][+-]?[0-9]+)?")


def wire_input(raw):
    require(0 < len(raw) <= WIRE_BYTES and raw.isascii() and raw.endswith(b"\n")
            and b"\r" not in raw, "invalid bounded request")
    head, reference, alternative = raw[:-1].split(b"\n")
    require(head == b"simumonde-inert-reference-v1", "unknown inert reference schema")
    arms=[]
    for line,label in ((reference,b"reference"),(alternative,b"alternative")):
        found,initial,coefficient=line.split(b"\t")
        require(found==label and all(len(v)<=40 and DECIMAL.fullmatch(v) for v in (initial,coefficient)),
                "unknown inert reference slots")
        arm=json.dumps({"schema":SCHEMA,"initial_amount":float(initial),
                        "decay_coefficient":float(coefficient)},sort_keys=True,allow_nan=False).encode("ascii")
        parse_request(arm)
        arms.append(arm)
    require(parse_request(arms[0])!=parse_request(arms[1]),"inert reference arms must differ")
    return arms


def wire_run(runtime,fixture,request):
    reference,alternative=wire_input(request)
    report=compare(runtime,fixture,reference,alternative)
    a,b=report["reference"],report["alternative"]
    out=[f"simumonde-osp-inert-native-v1\t{PACKAGE_SHA256}"]
    for raw,label in ((reference,"reference"),(alternative,"alternative")):
        initial,coefficient=parse_request(raw)
        out.append(f"{label}\t{initial:.17g}\t{coefficient:.17g}")
    for i,(before,after) in enumerate(zip(a["values"],b["values"],strict=True)):
        out.append(f"sample\t{i*200}\t{before:.17g}\t{after:.17g}")
    out.append("complete\t21\tsynthetic-mathematical-reference-only")
    return "\n".join(out)+"\n"


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runtime",type=Path,required=True)
    parser.add_argument("--upstream-fixture",type=Path,required=True)
    args=parser.parse_args()
    try:
        sys.stdout.write(wire_run(args.runtime,args.upstream_fixture,sys.stdin.buffer.read(WIRE_BYTES+1)))
    except (OSError,ValueError,TypeError,subprocess.SubprocessError):
        parser.exit(2,"inert reference worker refused\n")


if __name__=="__main__":
    main()
