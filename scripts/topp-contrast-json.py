#!/usr/bin/env python3
"""Compare previously verified synthetic trajectories without starting the provider."""
import argparse
from decimal import Decimal
import importlib.util
from pathlib import Path
import re
import subprocess
import sys
import zipfile

HEADER = "simumonde-topp-contrast-result-v1"
BRANCHES = ("production-factor", "response-factor")
CHANNELS = ("delta-glucose-mg-per-dl", "delta-insulin-uu-per-ml", "delta-beta-cell-mass-mg")
REAL = re.compile(r"-?[0-9]\.[0-9]{16}e-?[0-9]{1,3}")


def need(ok, message):
    if not ok:
        raise ValueError(message)


def load_fixed(name, file):
    path = Path(__file__).with_name(file)
    spec = importlib.util.spec_from_file_location(name, path)
    code = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(code)
    return code


def parse(output, case):
    need(type(output) is bytes and 0 < len(output) <= 8192 and output.isascii() and output.endswith(b"\n"),
         "invalid contrast framing")
    scope = case["scope"]
    clock = case["clock"]
    cut = case["cut"]
    grid = case["grid"]
    lines = iter(output.decode("ascii")[:-1].split("\n"))
    need(next(lines).split("\t") == [HEADER,scope,clock,str(cut),"numeric-recheck-only"],
         "unexpected contrast scope")
    need(next(lines).split("\t") == ["columns","branch","source-model-day",*CHANNELS],
         "unexpected contrast fields")
    result = {}
    for branch in BRANCHES:
        changed = None
        rows = []
        for day in grid:
            tag, arm, stamp, *values = next(lines).split("\t")
            need((tag,arm,stamp)==("delta",branch,str(day)) and len(values)==3
                 and all(REAL.fullmatch(v) and abs(Decimal(v)) <= 2000000 for v in values),
                 "invalid sampled difference")
            if any(Decimal(v) != 0 for v in values):
                need(day>cut,"difference before the common boundary")
                if changed is None:
                    changed=day
            rows.append({"source_model_day":day,**dict(zip(CHANNELS,values,strict=True))})
        need(next(lines).split("\t")==["first-nonzero-sampled-delta",branch,
             str(changed) if changed is not None else "none"], "incorrect first sampled difference")
        result[branch]={"first_nonzero_sampled_delta":changed,"samples":rows}
    need(next(lines) == f"complete\t{2 * len(grid)}" and next(lines,None) is None,
         "unexpected contrast suffix")
    return result


def compare(args,ctx,document,request,helpers):
    router,root,_,binary,operator=ctx
    original=router.KIT.read_regular(args.receipt,helpers.LIMIT)
    trace,_=helpers.verify_receipt(original,args.receipt_sha256,document,request,operator)
    lines=request.decode("ascii").splitlines()
    cut=int(lines[4].split("\t")[1])
    grid=[int(x.split("\t")[1]) for x in lines[5:] if x.startswith("sample-model-day\t")]
    payload=f"simumonde-topp-contrast-request-v1\t{len(request)}\t{len(trace)}\n".encode()+request+trace
    out=router.invoke(binary,["topp-reference-contrast-stdin"],payload,root)
    branches=parse(out,dict(scope=helpers.SCOPE,clock=helpers.CLOCK,cut=cut,grid=grid))
    return helpers.canonical({"schema":"simumonde-topp-json-contrast-v1","scope":helpers.SCOPE,
        "clock":helpers.CLOCK,**operator,"document_sha256":helpers.sha(document),
        "compiled_request_sha256":helpers.sha(request),"reference_receipt_sha256":args.receipt_sha256,
        "original_trace_sha256":helpers.sha(trace),"contrast_sha256":helpers.sha(out),
        "source_day_boundary":cut,"by_branch":branches,"native_executed":False,
        "reference_origin_independently_authenticated":False,"clinical_validation":False,
        "treatment_ranking":False,"delivery_authorized":False})


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("document",type=Path)
    parser.add_argument("--document-sha256",required=True)
    parser.add_argument("--receipt",type=Path,required=True)
    parser.add_argument("--receipt-sha256",required=True)
    parser.add_argument("--kit",type=Path,required=True)
    parser.add_argument("--kit-sha256",required=True)
    parser.add_argument("--expect-revision",required=True)
    args=parser.parse_args()
    try:
        frontend=load_fixed("_topp_contrast_compile","topp-reference-json.py")
        helpers=load_fixed("_topp_contrast_verified_receipt","topp-reconstruction-json.py")
        doc,request=frontend.document(args.document,args.document_sha256)
        with helpers.mounted(args) as ctx:
            output=compare(args,ctx,doc,request,helpers)
    except (OSError,ValueError,TypeError,KeyError,StopIteration,RecursionError,subprocess.SubprocessError,zipfile.BadZipFile) as error:
        parser.exit(2,f"Topp contrast refused: {error}\n")
    sys.stdout.buffer.write(output)


if __name__=="__main__":
    main()
