#!/usr/bin/env python3
"""Structured fictional inputs for the existing headless local study router."""
import argparse
from decimal import Decimal
import hashlib
import importlib.util
import json
from pathlib import Path
import re
import sys
import tempfile
from types import SimpleNamespace
import subprocess
import zipfile


sys.dont_write_bytecode=True
SCHEMA="simumonde-fictional-experiment-json-v1"
ROUTER="simumonde-fictional-study-router-v1"
LIMIT=16384
PROFILE=("sex_model","age_years","height_m","mass_kg")
ENGINES=("pulse-4.4.0","biogears-8.2.0")
OPERATORS=("provider_runtime","provider_runtime_sha256","provider_data",
           "provider_data_sha256","biogears_libdir")
TOKEN=re.compile(r"[a-z](?:[a-z0-9-]{0,62}[a-z0-9])?")
DECIMAL=re.compile(r"-?(?:0|[1-9][0-9]{0,9})(?:\.[0-9]{1,12})?")
DIGEST=re.compile(r"[0-9a-f]{64}")


def require(ok,message):
    if not ok:
        raise ValueError(message)


def digest(x):
    return hashlib.sha256(x).hexdigest()


def unique(pairs):
    result={}
    for key,value in pairs:
        require(key not in result,"duplicate JSON key")
        result[key]=value
    return result


def nonstandard_number(_):
    raise ValueError("nonfinite JSON value")


def ident(raw):
    require(type(raw) is str and TOKEN.fullmatch(raw) and "--" not in raw,"invalid experiment identifier")
    return raw


def number(raw, minimum, maximum):
    require(type(raw) is str and DECIMAL.fullmatch(raw),"expected a bounded decimal string")
    value=Decimal(raw)
    require(minimum<=value<=maximum and not (value==0 and raw.startswith("-")),"decimal outside local contract")
    return raw


def compile_request(raw):
    require(type(raw) is bytes and 0<len(raw)<=LIMIT and raw.isascii(),
            "expected one bounded ASCII JSON scenario")
    doc=json.loads(raw,object_pairs_hook=unique,parse_constant=nonstandard_number)
    mandatory={"schema","engine","model","profile","parameters","sample_ms"}
    require(type(doc) is dict and mandatory<=set(doc)<=mandatory|{"observe","posture"},
            "unexpected experiment fields")
    require(doc["schema"]==SCHEMA and doc["engine"] in ENGINES,"unsupported schema or explicit provider")
    engine=doc["engine"]
    model=ident(doc["model"])
    p=doc["profile"]
    require(type(p) is dict and set(p)==set(PROFILE) and p["sex_model"] in ("female","male"),
            "unexpected fictional profile fields")
    sex=p["sex_model"]
    age=number(p["age_years"],0,130)
    height=number(p["height_m"],Decimal("0.3"),3)
    mass=number(p["mass_kg"],1,500)
    params=doc["parameters"]
    require(type(params) is dict and len(params)<=12,"unexpected experiment parameters")
    authored={ident(key):number(value,-10**9,10**9) for key,value in params.items()}
    offsets=doc["sample_ms"]
    require(type(offsets) is list and 3<=len(offsets)<=16 and
            all(type(t) is int and 0<=t<=4294967295 for t in offsets) and offsets[0]==0
            and all(a<b for a,b in zip(offsets,offsets[1:])),"invalid ordered sample clock")
    observations=doc.get("observe",[])
    require(type(observations) is list and len(observations)<=12,"invalid observation selection")
    known=[ident(c) for c in observations]
    require(len(known)==len(set(known)),"duplicate observation")
    lines=[ROUTER,"engine\t"+engine,"","simumonde-fictional-experiment-v1",
           "\t".join(("profile",sex,age,height,mass)),"model\t"+model]
    lines.extend(f"parameter\t{key}\t{value}" for key,value in sorted(authored.items()))
    if "posture" in doc:
        require(type(doc["posture"]) is str and doc["posture"]=="unspecified",
                "unsupported explicit posture")
        lines.append("posture\t"+doc["posture"])
    lines.extend("observe\t"+name for name in sorted(known))
    lines.extend(f"sample-ms\t{offset}" for offset in offsets)
    return ("\n".join(lines)+"\n").encode("ascii")


def load_router():
    path=Path(__file__).with_name("run-local-study-kit.py")
    spec=importlib.util.spec_from_file_location("_p01_json_local_router",path)
    module=importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def inspect_args(args):
    chosen=[getattr(args,key) is not None for key in OPERATORS]
    has_kit=(args.kit is not None,args.kit_sha256 is not None,args.expect_revision is not None)
    if args.action=="compile":
        require(not any(chosen) and not any(has_kit),"compile accepts no execution or kit arguments")
    else:
        require(all(has_kit) and args.document_sha256 is not None,
                "check or run requires exact kit and document digests")
        require(any(chosen)==(args.action=="run"),"check cannot accept native inputs; run needs an explicit provider setup")


def document(args):
    inspect_args(args)
    require(args.document.is_file(),"expected one local JSON document")
    with args.document.open("rb") as source:
        raw=source.read(LIMIT+1)
    if args.document_sha256 is not None:
        require(DIGEST.fullmatch(args.document_sha256) and digest(raw)==args.document_sha256,
                "JSON document does not match the caller's expected digest")
    return raw,compile_request(raw)


def dispatch(args,raw,compiled):
    router=load_router()
    with tempfile.TemporaryDirectory(prefix="simumonde-json-local-experiment-") as work:
        request=Path(work)/"authored.tsv"
        with request.open("xb") as file:
            file.write(compiled)
        inner=SimpleNamespace(kit=args.kit,kit_sha256=args.kit_sha256,expect_revision=args.expect_revision,
            request=request,execute=args.action=="run",**{key:getattr(args,key) for key in OPERATORS})
        receipt=router.run(inner)
    engine=compiled.split(b"\n",2)[1].split(b"\t",1)[1].decode("ascii")
    require(receipt["selected_engine"]==engine and receipt["request_sha256"]==digest(compiled)
            and receipt["native_executed"] is (args.action=="run") and receipt["clinical_validation"] is False
            and receipt["delivery_authorized"] is False and receipt["state_coupling"] is False,
            "verified local router result did not match the compiled experiment")
    return router.KIT.canonical({"schema":"simumonde-fictional-experiment-json-result-v1","action":args.action,
        "document_sha256":digest(raw),"compiled_request_sha256":digest(compiled),"receipt":receipt})


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action",choices=("compile","check","run"))
    parser.add_argument("document",type=Path)
    parser.add_argument("--document-sha256")
    parser.add_argument("--kit",type=Path)
    parser.add_argument("--kit-sha256")
    parser.add_argument("--expect-revision")
    for option in ("provider-runtime","provider-data","biogears-libdir"):
        parser.add_argument("--"+option,type=Path)
    for option in ("provider-runtime-sha256","provider-data-sha256"):
        parser.add_argument("--"+option)
    args=parser.parse_args()
    try:
        raw,compiled=document(args)
        result=compiled if args.action=="compile" else dispatch(args,raw,compiled)
    except (OSError,ValueError,TypeError,KeyError,RecursionError,subprocess.SubprocessError,zipfile.BadZipFile) as error:
        parser.exit(2,f"local structured experiment refused: {error}\n")
    sys.stdout.buffer.write(result)


if __name__=="__main__":
    main()
