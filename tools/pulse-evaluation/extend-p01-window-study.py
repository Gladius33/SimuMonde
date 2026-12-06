#!/usr/bin/env python3
"""Verify or recalculate a longer fictional support window, never restore it."""
import argparse
import binascii
import importlib.util
import os
from pathlib import Path
import subprocess

from study_inputs import RECEIPT_LIMIT, REQUEST_LIMIT, SHA_RE, digest, read_regular, require
from window_prefix import compare_observed_prefix, compare_pinned_receipts, prepare_extension

SCOPE = "fictional-training-only"


def study_helpers():
    path=Path(__file__).with_name("p01-study.py")
    spec=importlib.util.spec_from_file_location("_p01_window_extension_study",path)
    require(spec is not None and spec.loader is not None,"trusted study helpers unavailable")
    study=importlib.util.module_from_spec(spec)
    spec.loader.exec_module(study)
    return study


def recompute(study, prior_raw, prior_pin, later_request, expected, rust, pulse, data, *, parallel_window=False):
    require(isinstance(prior_pin,str) and SHA_RE.fullmatch(prior_pin) and digest(prior_raw)==prior_pin,
            "prior receipt does not match the operator-supplied digest")
    prior,first_request,first_trace=study.decode_receipt(prior_raw)
    require(prior["identity"]==expected,"different native execution identity")
    prepare_extension(first_request,later_request)
    later_trace=study.run_study(rust,pulse,data,expected,later_request,parallel_window=parallel_window)
    measured=compare_observed_prefix(first_request,first_trace,later_request,later_trace)
    extended=study.canonical(study.receipt(later_request,later_trace,expected))
    require(len(extended)<=RECEIPT_LIMIT,"extended receipt exceeds the bound")
    return extended,{"schema":"simumonde-p01-recomputed-support-window-prefix-v1","scope":SCOPE,
                     "prior_receipt_sha256":prior_pin,"extended_receipt_sha256":digest(extended),
                     **measured,"solver_executed":True,"recomputed_from_start":True,
                     "native_state_restored":False,"authenticity_established":False,"clinical_validation":False,
                     "schedule":"parallel-independent-windows" if parallel_window else "serial"}


def main(argv=None):
    parser=argparse.ArgumentParser(description=__doc__)
    modes=parser.add_subparsers(dest="action",required=True)
    check=modes.add_parser("check",help="verify the prefix of two receipts without native execution")
    extend=modes.add_parser("extend",help="recompute an appended observation window from the beginning")
    for mode in (check,extend):
        mode.add_argument("prior_receipt",type=Path)
        mode.add_argument("--prior-sha256",required=True)
    check.add_argument("extended_receipt",type=Path)
    check.add_argument("--extended-sha256",required=True)
    extend.add_argument("--request",type=Path,required=True)
    extend.add_argument("--output",type=Path,required=True)
    extend.add_argument("--parallel-window",action="store_true")
    for field in ("rust","pulse","data"):
        extend.add_argument("--"+field,type=Path,required=True)
    for pin in ("rust-sha256","pulse-sha256","technical-manifest-sha256"):
        extend.add_argument("--"+pin,required=True)
    args=parser.parse_args(argv)
    try:
        study=study_helpers()
        prior=read_regular(args.prior_receipt,RECEIPT_LIMIT)
        if args.action=="check":
            report=compare_pinned_receipts(prior,args.prior_sha256,read_regular(args.extended_receipt,RECEIPT_LIMIT),
                                           args.extended_sha256,study.decode_receipt)
        else:
            require(not os.path.lexists(args.output),"extended receipt must use a new output path")
            expected={"rust_api_sha256":args.rust_sha256,"pulse_probe_sha256":args.pulse_sha256,
                      "technical_manifest_sha256":args.technical_manifest_sha256}
            require(all(SHA_RE.fullmatch(x) for x in expected.values()),"recompute requires three trusted digests")
            raw,report=recompute(study,prior,args.prior_sha256,read_regular(args.request,REQUEST_LIMIT),expected,
                                 args.rust,args.pulse,args.data,parallel_window=args.parallel_window)
            study.capture_file(args.output,raw)
        print(study.canonical(report).decode().strip())
        return 0
    except (OSError,ValueError,binascii.Error,RecursionError,subprocess.TimeoutExpired) as error:
        parser.exit(2,f"window extension refused: {error}\n")


if __name__=="__main__":
    raise SystemExit(main())
