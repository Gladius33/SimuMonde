#!/usr/bin/env python3
"""Verify or repeat a pinned fictional scenario from its original inputs."""
import argparse
import importlib.util
import json
import subprocess
import sys
import tempfile
from pathlib import Path
from types import SimpleNamespace
import zipfile


sys.dont_write_bytecode=True
HERE=Path(__file__).parent
OPERATORS=("provider_runtime","provider_runtime_sha256","provider_data",
           "provider_data_sha256","biogears_libdir")
SUPPORTED=("pulse-4.4.0","biogears-8.2.0")


def load(name,file):
    spec=importlib.util.spec_from_file_location(name,HERE/file)
    module=importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


MATCH=load("_local_reproduce_comparator","compare-local-study-receipts.py")
RUN=load("_local_reproduce_runner","run-local-study-kit.py")
require=RUN.KIT.require


def checked_recipe(receipt, expected_receipt_sha, request, kit_sha, expected_revision):
    require(type(expected_receipt_sha) is str and bool(MATCH.DIGEST.fullmatch(expected_receipt_sha))
            and MATCH.sha(receipt)==expected_receipt_sha, "previous receipt bytes do not match the pinned digest")
    source=MATCH.checked(receipt)
    require(source["revision"]==expected_revision and source["kit_sha256"]==kit_sha,
            "previous run belongs to a different kit or revision")
    require(source["selected_engine"] in SUPPORTED, "unsupported provider for fresh reproduction")
    require(0<len(request)<=65536 and request.isascii() and MATCH.sha(request)==source["request_sha256"],
            "authored request differs from the previous run")
    header,split,_=request.partition(b"\n\n")
    wanted=f"simumonde-fictional-study-router-v1\nengine\t{source['selected_engine']}".encode("ascii")
    require(split and header==wanted,"previous provider is not the selected explicit owner")
    return source


def checked_structured_receipt(outer, expected_sha, document):
    """Bind the byte-pinned JSON input to its canonical inner execution receipt."""
    require(type(expected_sha) is str and MATCH.DIGEST.fullmatch(expected_sha)
            and type(outer) is bytes and 0<len(outer)<=MATCH.MAX_RECEIPT and outer.isascii()
            and MATCH.sha(outer)==expected_sha,
            "structured receipt bytes do not match the pinned digest")
    wrapper=json.loads(outer)
    require(type(wrapper) is dict
            and set(wrapper)=={"schema","action","document_sha256","compiled_request_sha256","receipt"}
            and MATCH.canonical(wrapper)==outer
            and wrapper["schema"]=="simumonde-fictional-experiment-json-result-v1"
            and wrapper["action"]=="run","not a canonical executed structured receipt")
    require(MATCH.sha(document)==wrapper["document_sha256"],"structured receipt names different document bytes")
    author=load("_local_reproduce_json_author","local-experiment-json.py")
    request=author.compile_request(document)
    require(MATCH.sha(request)==wrapper["compiled_request_sha256"],"structured receipt names different compiled bytes")
    previous=MATCH.canonical(wrapper["receipt"])
    inner=MATCH.checked(previous)
    require(inner["request_sha256"]==wrapper["compiled_request_sha256"],
            "structured receipt does not bind the embedded native request")
    wire=request.split(b"\n",4)[3]
    if wire==author.TIMING_WIRE.encode("ascii"):
        author.check_timing_output(document,inner,True)
    if wire in (author.TIMING_PANEL_WIRE.encode("ascii"),author.TIMING_TRAJECTORY_WIRE.encode("ascii")):
        author.check_timing_panel_output(document,inner,True)
    return previous,request


def verify_preflight(previous, ready):
    require(all(previous[key]==ready[key] for key in
                ("revision","kit_sha256","runtime_sha256","program_sha256","request_sha256","selected_engine")),
            "installed preflight does not reproduce the original software and input identities")
    require(ready["native_executed"] is False and ready["provider_identity"] is None
            and ready["clinical_validation"] is False, "installed preflight exceeded its nonexecuting scope")


def operator_contract(source,args):
    given={key for key in OPERATORS if getattr(args,key) is not None}
    if args.action=="check":
        require(not given,"check accepts no native operator inputs")
        return
    identity=source["provider_identity"]
    required={"provider_runtime","provider_runtime_sha256"}
    if source["selected_engine"]=="pulse-4.4.0":
        required.update(("provider_data","provider_data_sha256"))
        require(args.provider_data_sha256==identity["technical_asset_manifest_sha256"],
                "configured data manifest differs from the original run")
    elif "biogears_libraries_sha256" in identity:
        required.add("biogears_libdir")
    require(given==required and args.provider_runtime_sha256==identity["entrypoint_sha256"],
            "operator executable or SDK scope differs from the original run")


def runner_args(args,authored,native,two_workers=False,four_workers=False):
    return SimpleNamespace(
        kit=args.kit,kit_sha256=args.kit_sha256,expect_revision=args.expect_revision,
        request=authored,execute=native,panel_two_workers=native and two_workers,
        panel_four_workers=native and four_workers,
        **{key:getattr(args,key) if native else None for key in OPERATORS})


def reproduce(args):
    panel_replay=getattr(args,"panel_replay",None)
    require(panel_replay is None or (args.action=="fresh" and panel_replay in ("workers","cross-check","four-workers","cross-check-four")),
            "panel replay requires an explicit fresh execution")
    input_format=getattr(args,"input_format","tsv")
    require(input_format in ("tsv","json"),"unknown replay input format")
    previous=RUN.KIT.read_regular(args.receipt,MATCH.MAX_RECEIPT)
    request=RUN.KIT.read_regular(args.request,16384 if input_format=="json" else 65536)
    original_receipt_sha=args.receipt_sha256
    document_sha=None
    if input_format=="json":
        document_sha=MATCH.sha(request)
        previous,request=checked_structured_receipt(previous,original_receipt_sha,request)
    inner_receipt_sha=MATCH.sha(previous) if input_format=="json" else original_receipt_sha
    source=checked_recipe(previous,inner_receipt_sha,request,args.kit_sha256,args.expect_revision)
    operator_contract(source,args)
    with tempfile.TemporaryDirectory(prefix="simumonde-fresh-reproduction-") as work:
        authored=Path(work)/"authored.tsv"
        with authored.open("xb") as file:
            file.write(request)
        dry=RUN.run(runner_args(args,authored,False))
        verify_preflight(source,dry)
        result={"schema":"simumonde-local-fresh-reproduction-v1",
                "action":args.action,"revision":source["revision"],"kit_sha256":source["kit_sha256"],
                "request_sha256":source["request_sha256"],"original_receipt_sha256":original_receipt_sha,
                "selected_engine":source["selected_engine"],"fresh_provider_executed":False,
                "prior_execution_authenticated":False,"native_state_restored":False,"clinical_validation":False}
        if input_format=="json":
            result.update(input_format="json",document_sha256=document_sha,original_native_receipt_sha256=inner_receipt_sha)
        if args.action=="fresh":
            if panel_replay:
                RUN.require_panel_preflight(dry["rendered_output"].encode("ascii"),source["selected_engine"])
                result["panel_replay"]=panel_replay
            now=RUN.run(runner_args(args,authored,True,panel_replay=="workers",panel_replay=="four-workers"))
            raw=RUN.KIT.canonical(now)
            observed=MATCH.compare(previous,raw)
            result.update(fresh_provider_executed=True, current_receipt_sha256=MATCH.sha(raw),
                          exact_observation_match=observed["exact_output_match"], output_sha256=observed["output_sha256"])
            if panel_replay in ("cross-check","cross-check-four"):
                four=panel_replay=="cross-check-four"
                count="four" if four else "two"
                worker=RUN.run(runner_args(args,authored,True,not four,four))
                worker_raw=RUN.KIT.canonical(worker)
                native_match=MATCH.compare(raw,worker_raw)
                result.update({
                    f"{count}_worker_receipt_sha256":MATCH.sha(worker_raw),
                    f"{count}_worker_output_sha256":worker["output_sha256"],
                    f"serial_matches_{count}_workers":native_match["exact_output_match"],
                    "exact_observation_match":observed["exact_output_match"] and native_match["exact_output_match"],
                })
    return result


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action",choices=("check","fresh"))
    parser.add_argument("kit",type=Path)
    parser.add_argument("--kit-sha256",required=True)
    parser.add_argument("--expect-revision",required=True)
    parser.add_argument("--request",type=Path,required=True)
    parser.add_argument("--input-format",choices=("tsv","json"),default="tsv",
                        help="read a pinned JSON experiment and its untouched structured run receipt")
    parser.add_argument("--receipt",type=Path,required=True)
    parser.add_argument("--receipt-sha256",required=True)
    parser.add_argument("--panel-replay",choices=("workers","cross-check","four-workers","cross-check-four"),
                        help="replay a fictional Pulse panel in parallel or compare with a fresh serial run")
    for name in ("provider-runtime","provider-data","biogears-libdir"):
        parser.add_argument("--"+name,type=Path)
    for name in ("provider-runtime-sha256","provider-data-sha256"):
        parser.add_argument("--"+name)
    args=parser.parse_args()
    try:
        result=reproduce(args)
    except (OSError,ValueError,TypeError,KeyError,RecursionError,subprocess.SubprocessError,zipfile.BadZipFile) as error:
        parser.exit(2,f"fresh local reproduction refused: {error}\n")
    sys.stdout.buffer.write(RUN.KIT.canonical(result))
    return 1 if result.get("exact_observation_match") is False else 0


if __name__=="__main__":
    raise SystemExit(main())
