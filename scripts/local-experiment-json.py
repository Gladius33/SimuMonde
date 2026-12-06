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
