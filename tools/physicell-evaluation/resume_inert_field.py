#!/usr/bin/env python3
"""Resume only the audited cell-free mathematical field in a fresh native process."""
import argparse
from pathlib import Path
import platform
import subprocess
import sys

from fixture_runtime import BINARY_MAX, read_regular
from inert_field_checkpoint import CHECKPOINT_LIMIT, checkpoint, exact_suffix, read_checkpoint, resume_input
from inert_field_ledger import MAX_RECEIPT, canonical, field_capture
from inert_field_ledger_verify import require


def reopen(original,saved,path):
    state=read_checkpoint(original,saved)
    require(sys.platform=="linux" and platform.machine()=="x86_64","native proof targets Linux x86-64")
    probe=read_regular(path.resolve(strict=True),BINARY_MAX,state["field_binary_sha256"])
    wire=resume_input(original,saved)
    first,second=(field_capture(probe,wire) for _ in range(2))
    require(first==second,"fresh restored native processes do not agree")
    report=exact_suffix(original,saved,first)
    return report|{"schema":"simumonde-inert-field-resume-result-v1","native_processes":2,
                   "field_binary_sha256":state["field_binary_sha256"],"clinical_validation":False}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    modes=parser.add_subparsers(dest="action",required=True)
    save=modes.add_parser("checkpoint")
    save.add_argument("receipt",type=Path)
    save.add_argument("boundary",type=int)
    resume=modes.add_parser("resume")
    resume.add_argument("receipt",type=Path)
    resume.add_argument("checkpoint",type=Path)
    resume.add_argument("--field-binary",required=True,type=Path)
    args=parser.parse_args()
    try:
        original=read_regular(args.receipt,MAX_RECEIPT)
        if args.action=="checkpoint":
            result=checkpoint(original,args.boundary)
        else:
            result=reopen(original,read_regular(args.checkpoint,CHECKPOINT_LIMIT),args.field_binary)
        sys.stdout.buffer.write(canonical(result))
    except (OSError,ValueError,TypeError,KeyError,RecursionError,subprocess.SubprocessError) as error:
        parser.exit(2,f"unitless field resume refused: {error}\n")


if __name__=="__main__":
    main()
