#!/usr/bin/env python3
"""Structured fictional inputs for the existing headless local study router."""
import argparse
from decimal import Decimal
import hashlib
import hmac
import importlib.util
import json
import math
import os
from pathlib import Path
import re
import stat
import sys
import tempfile
from types import SimpleNamespace
import subprocess
import zipfile


sys.dont_write_bytecode=True
SCHEMA="simumonde-fictional-experiment-json-v1"
ROUTER="simumonde-fictional-study-router-v1"
PANEL_SCHEMA="simumonde-fictional-exercise-panel-json-v1"
PANEL_WIRE="simumonde-fictional-exercise-panel-v1"
COMPARISON_SCHEMA="simumonde-fictional-conditioned-comparison-json-v1"
CONDITIONED_PANEL_SCHEMA="simumonde-fictional-conditioned-panel-json-v1"
COMPARISON_WIRE="simumonde-synthetic-conditioned-comparison-v1"
TIMING_SCHEMA="simumonde-fictional-copd-timing-pair-json-v1"
TIMING_PANEL_SCHEMA="simumonde-fictional-copd-timing-panel-json-v1"
TIMING_PANEL_WIRE="simumonde-fictional-copd-timing-panel-v1"
TIMING_PANEL_POLICY="four-separated-fictional-timing-studies-not-clinical"
TIMING_TRAJECTORY_SCHEMA="simumonde-fictional-copd-timing-panel-trajectory-json-v2"
TIMING_TRAJECTORY_WIRE="simumonde-fictional-copd-timing-panel-trajectory-v2"
TIMING_TRAJECTORY_POLICY="four-separated-fictional-timing-studies-with-observations-not-clinical"
BATCH_SCHEMA="simumonde-fictional-experiment-batch-json-v1"
BATCH_MANIFEST="simumonde-fictional-experiment-batch-compilation-v1"
BATCH_PLAN="simumonde-fictional-experiment-batch-plan-v1"
BATCH_INSTALLATION=("revision","kit_sha256","runtime_sha256","program_sha256")
BATCH_AUDIT_INPUTS=("batch_plan","batch_plan_sha256","batch_receipt","batch_receipt_sha256",
                    "batch_repeat","batch_repeat_sha256")
TIMING_WIRE="simumonde-fictional-copd-timing-pair-v1"
TIMING_POLICY="paired-fictional-withdrawal-timing-not-clinical"

PANEL_LABEL=re.compile(r"[a-z](?:[a-z0-9-]{0,22}[a-z0-9])?")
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


def compile_panel(doc):
    require(set(doc)=={"schema","engine","subjects","window_ms","control_levels","sample_ms"}
            and doc["engine"] in ENGINES,"unexpected panel fields or provider")
    subjects=doc["subjects"]
    require(type(subjects) is list and len(subjects)==2,"expected two fictional subjects")
    lines=[ROUTER,"engine\t"+doc["engine"],"",PANEL_WIRE,"engine\t"+doc["engine"]]
    labels=set()
    for subject in subjects:
        require(type(subject) is dict and set(subject)=={"label",*PROFILE},
                "unexpected fictional panel subject fields")
        label=subject["label"]
        require(type(label) is str and PANEL_LABEL.fullmatch(label) and label not in labels,
                "invalid or duplicate panel label")
        labels.add(label)
        sex=subject["sex_model"]
        require(sex in ("female","male"),"unsupported fictional sex model")
        lines.append("\t".join(("subject",label,sex,number(subject["age_years"],18,65),
                                number(subject["height_m"],1,Decimal("2.5")),
                                number(subject["mass_kg"],30,200))))
    aligned=lambda t: type(t) is int and 0<=t<=60_000 and t%100==0
    grid,window=doc["sample_ms"],doc["window_ms"]
    require(type(grid) is list and 4<=len(grid)<=16 and all(map(aligned,grid))
            and grid[0]==0 and all(a<b for a,b in zip(grid,grid[1:])),"invalid panel sample clock")
    require(type(window) is list and len(window)==2 and all(map(aligned,window))
            and 0<window[0]<window[1]<grid[-1] and all(x in grid for x in window),
            "panel boundaries must be observed in order")
    levels=doc["control_levels"]
    require(type(levels) is list and len(levels)==2,"expected two fictional control levels")
    low,high=(number(x,0,Decimal("0.3")) for x in levels)
    require(0<Decimal(low)<Decimal(high),"panel controls must be positive and distinct")
    lines.append(f"window-ms\t{window[0]}\t{window[1]}")
    lines.extend("level\t"+level for level in (low,high))
    lines.extend(f"sample-ms\t{t}" for t in grid)
    compiled=("\n".join(lines)+"\n").encode("ascii")
    require(len(compiled)<=2048,"compiled panel exceeds the bounded wire contract")
    return compiled


def compile_timing_pair(doc):
    require(set(doc)=={"schema","engine","profile","initial_shape","perturbed_shape",
                        "event_ms","selection_start_ms","withdrawal_ms","sample_ms"}
            and doc["engine"]=="pulse-4.4.0","timing pair requires the declared Pulse provider")
    profile=doc["profile"]
    require(type(profile) is dict and set(profile)==set(PROFILE)
            and profile["sex_model"] in ("female","male"),"invalid fictional profile fields")
    profile_row=("profile",profile["sex_model"],number(profile["age_years"],18,65),
                 number(profile["height_m"],1,Decimal("2.5")),number(profile["mass_kg"],30,200))
    def shape(values,maximum):
        require(type(values) is list and len(values)==3,"expected three normalized fictional coefficients")
        return [number(v,0,maximum) for v in values]
    initial=shape(doc["initial_shape"],Decimal("0.35"))
    perturbed=shape(doc["perturbed_shape"],Decimal("0.6"))
    a,b=[tuple(map(Decimal,v)) for v in (initial,perturbed)]
    require(any(a) and a!=b and all(x<=y for x,y in zip(a,b,strict=True)),
            "expected one increasing fictional perturbation")
    aligned=lambda t: type(t) is int and 0<=t<=60_000 and t%100==0
    grid,withdraw=doc["sample_ms"],doc["withdrawal_ms"]
    event,start=doc["event_ms"],doc["selection_start_ms"]
    require(type(grid) is list and 6<=len(grid)<=16 and all(map(aligned,grid))
            and grid[0]==0 and all(a<b for a,b in zip(grid,grid[1:])),"invalid timing sample grid")
    require(aligned(event) and aligned(start) and type(withdraw) is list and len(withdraw)==2
            and all(map(aligned,withdraw)) and 0<event<start<withdraw[0]<withdraw[1]<grid[-1]
            and all(t in grid for t in (event,start,*withdraw)),"timing boundaries must be observed in order")
    lines=[ROUTER,"engine\tpulse-4.4.0","",TIMING_WIRE,"\t".join(profile_row),
           "\t".join(("initial-shape",*initial)),
           "\t".join(("exacerbation",str(event),*perturbed)),
           f"withdrawal-pair\t{start}\t{withdraw[0]}\t{withdraw[1]}"]
    lines.extend(f"sample\t{t}" for t in grid)
    return ("\n".join(lines)+"\n").encode("ascii")



def compile_timing_panel(doc):
    require(set(doc)=={"schema","engine","subjects","initial_shape","perturbed_shape",
                        "event_ms","selection_start_ms","withdrawal_ms","sample_ms"}
            and doc["engine"]=="pulse-4.4.0","timing panel requires the declared Pulse provider")
    subjects=doc["subjects"]
    require(type(subjects) is list and len(subjects)==2,"expected two fictional timing subjects")
    common={key:value for key,value in doc.items() if key!="subjects"}
    common["schema"]=TIMING_SCHEMA
    labels, profiles, subject_rows = set(), set(), []
    tail = None
    for subject in subjects:
        require(type(subject) is dict and set(subject)=={"label",*PROFILE},
                "unexpected fictional timing subject fields")
        label=subject["label"]
        require(type(label) is str and PANEL_LABEL.fullmatch(label) and label not in labels,
                "invalid or duplicate timing subject label")
        profile={key:subject[key] for key in PROFILE}
        _,_,_,_,row,*schedule=compile_timing_pair({**common,"profile":profile}).splitlines()
        identity=(profile["sex_model"],*(Decimal(profile[key]) for key in PROFILE[1:]))
        require(identity not in profiles,"expected two different fictional timing profiles")
        labels.add(label)
        profiles.add(identity)
        subject_rows.append(b"subject\t"+label.encode("ascii")+b"\t"+row.split(b"\t",1)[1])
        require(tail is None or tail==schedule,"timing subjects must share an exact schedule")
        tail=schedule
    compiled=b"\n".join([ROUTER.encode("ascii"),b"engine\tpulse-4.4.0",b"",
                         (TIMING_TRAJECTORY_WIRE if doc["schema"]==TIMING_TRAJECTORY_SCHEMA
                          else TIMING_PANEL_WIRE).encode("ascii"),*subject_rows,*tail])+b"\n"
    require(len(compiled)<=2048,"compiled timing panel exceeds the bounded wire contract")
    return compiled


def comparison_frontier(reference,alternate):
    # A different spelling or a no-op command is not a new experiment.
    left,right=({t:float(v) for t,v in schedule} for schedule in (reference,alternate))
    a=b=None
    for at in sorted(left.keys()|right.keys()):
        a=left.get(at,a)
        b=right.get(at,b)
        if a!=b:
            return at
    raise ValueError("the two effective control schedules are identical")


def compile_conditioned_comparison(doc):
    require(set(doc)=={"schema","engine","profile","condition","control","reference","alternate","sample_ms"}
            and doc["engine"]=="pulse-4.4.0","conditioned comparison requires the declared Pulse provider")
    profile=doc["profile"]
    require(type(profile) is dict and set(profile)==set(PROFILE)
            and profile["sex_model"] in ("female","male"),"invalid fictional profile fields")
    profile_row=("profile",profile["sex_model"],number(profile["age_years"],0,130),
                 number(profile["height_m"],Decimal("0.3"),3),number(profile["mass_kg"],1,500))
    condition=doc["condition"]
    require(type(condition) is dict and set(condition)=={"model","normalized_input"}
            and condition["model"]=="chronic-anemia","unsupported fictional starting condition")
    normalized=number(condition["normalized_input"],0,1)
    control=ident(doc["control"])
    aligned=lambda t: type(t) is int and 0<=t<=60000 and t%20==0
    grid=doc["sample_ms"]
    require(type(grid) is list and 2<=len(grid)<=33 and all(map(aligned,grid))
            and grid[0]==0 and all(a<b for a,b in zip(grid,grid[1:])),"invalid common Pulse sample grid")
    schedules=[]
    for arm in ("reference","alternate"):
        schedule=doc[arm]
        require(type(schedule) is list and 1<=len(schedule)<=8,"invalid bounded comparison schedule")
        rows=[]
        for change in schedule:
            require(type(change) is dict and set(change)=={"offset_ms","level"},"invalid model control fields")
            at=change["offset_ms"]
            require(aligned(at) and at<grid[-1],"control must precede the common horizon")
            rows.append((at,number(change["level"],0,1)))
        require(rows[0][0]==0 and all(a[0]<b[0] for a,b in zip(rows,rows[1:])),
                "control schedule must start at zero and increase")
        schedules.append(rows)
    comparison_frontier(*schedules)
    lines=[ROUTER,"engine\tpulse-4.4.0","",COMPARISON_WIRE,"\t".join(profile_row),
           "condition\t"+condition["model"]+"\t"+normalized,"control\t"+control]
    for arm,rows in zip(("reference","alternate"),schedules,strict=True):
        lines.extend(f"{arm}\t{at}\t{level}" for at,level in rows)
    # The native wire implies the zero observation.
    lines.extend(f"sample\t{at}" for at in grid[1:])
    return ("\n".join(lines)+"\n").encode("ascii")


def conditioned_panel_documents(raw):
    require(type(raw) is bytes and 0<len(raw)<=LIMIT and raw.isascii(),
            "expected one bounded ASCII fictional panel")
    doc=json.loads(raw,object_pairs_hook=unique,parse_constant=nonstandard_number)
    require(type(doc) is dict and set(doc)=={"schema","engine","subjects","condition","control",
                                            "reference","alternate","sample_ms"}
            and doc["schema"]==CONDITIONED_PANEL_SCHEMA and doc["engine"]=="pulse-4.4.0"
            and doc["control"]=="exercise", "unsupported fictional conditioned panel contract")
    subjects=doc["subjects"]
    require(type(subjects) is list and len(subjects)==2,"expected two independently authored fictional subjects")
    shared={key:doc[key] for key in ("engine","condition","control","reference","alternate","sample_ms")}
    rows={}
    profiles=set()
    for subject in subjects:
        require(type(subject) is dict and set(subject)=={"label",*PROFILE},
                "unexpected fictional panel subject fields")
        label=subject["label"]
        require(type(label) is str and PANEL_LABEL.fullmatch(label) and label not in rows,
                "invalid or duplicate panel label")
        profile={key:subject[key] for key in PROFILE}
        child={"schema":COMPARISON_SCHEMA,"profile":profile,**shared}
        shaped=(json.dumps(child,sort_keys=True,separators=(",",":"),ensure_ascii=True)+"\n").encode("ascii")
        wire=compile_conditioned_comparison(child)
        identity=(profile["sex_model"],*(Decimal(profile[key]) for key in PROFILE[1:]))
        require(identity not in profiles, "conditioned panel requires different effective fictional profiles")
        profiles.add(identity)
        rows[label]=(shaped,wire)
    return [(label,*rows[label]) for label in sorted(rows)]


def compile_request(raw):
    require(type(raw) is bytes and 0<len(raw)<=LIMIT and raw.isascii(),
            "expected one bounded ASCII JSON scenario")
    doc=json.loads(raw,object_pairs_hook=unique,parse_constant=nonstandard_number)
    if type(doc) is dict and doc.get("schema")==PANEL_SCHEMA:
        return compile_panel(doc)
    if type(doc) is dict and doc.get("schema")==COMPARISON_SCHEMA:
        return compile_conditioned_comparison(doc)
    if type(doc) is dict and doc.get("schema")==TIMING_SCHEMA:
        return compile_timing_pair(doc)
    if type(doc) is dict and doc.get("schema") in (TIMING_PANEL_SCHEMA,TIMING_TRAJECTORY_SCHEMA):
        return compile_timing_panel(doc)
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


def batch_jobs(raw):
    """Compile independent fictional cases, each retaining its exact input."""
    require(type(raw) is bytes and 0<len(raw)<=LIMIT and raw.isascii(),
            "expected one bounded ASCII batch")
    batch=json.loads(raw,object_pairs_hook=unique,parse_constant=nonstandard_number)
    require(type(batch) is dict and set(batch)=={"schema","engine","cases"}
            and batch["schema"]==BATCH_SCHEMA and batch["engine"] in ENGINES,
            "unsupported fictional batch schema or provider")
    cases=batch["cases"]
    require(type(cases) is list and 2<=len(cases)<=4,"expected two to four independent cases")
    seen=set()
    jobs=[]
    for case in cases:
        require(type(case) is dict and set(case)=={"label","experiment"},"invalid labelled case")
        label=case["label"]
        doc=case["experiment"]
        require(type(label) is str and PANEL_LABEL.fullmatch(label) and label not in {j[0] for j in jobs},
                "invalid or duplicate batch label")
        require(type(doc) is dict and doc.get("schema")==SCHEMA and doc.get("engine")==batch["engine"],
                "each case must select the exact batch provider and the experiment schema")
        body=canonical_batch(doc)
        compiled=compile_request(body)
        fields=doc["profile"]
        semantic=(doc["model"],fields["sex_model"],*(Decimal(fields[k]) for k in PROFILE[1:]),
                  tuple((k,Decimal(v)) for k,v in sorted(doc["parameters"].items())),
                  tuple(sorted(doc.get("observe",[]))),doc.get("posture"),tuple(doc["sample_ms"]))
        require(semantic not in seen,"duplicate effective fictional case")
        seen.add(semantic)
        jobs.append((label,body,compiled,doc["model"]))
    return batch["engine"],jobs


def canonical_batch(value):
    return (json.dumps(value,sort_keys=True,separators=(",",":"),ensure_ascii=True,allow_nan=False)
            +"\n").encode("ascii")


def compile_batch(raw):
    engine,jobs=batch_jobs(raw)
    return canonical_batch({"schema":BATCH_MANIFEST,"document_sha256":digest(raw),"engine":engine,
                            "cases":[{"label":label,"model":model,"input_sha256":digest(body),
                                      "request_sha256":digest(request)}
                                     for label,body,request,model in jobs],
                            "native_executed":False,"clinical_validation":False})


def describe_contract(raw, requested=None):
    require(type(raw) is bytes and 0<len(raw)<=32768 and raw.isascii() and raw.endswith(b"\n"),
            "invalid bounded provider declaration")
    rows=[row.split("\t") for row in raw[:-1].decode("ascii").split("\n")]
    require(len(rows)>=5 and rows[0]==["simumonde-fictional-experiment-contract-v1",
            "simumonde-fictional-experiment-v1","declaration-only","installation-unchecked",
            "clinical-use-unsupported"],"unexpected provider contract identity")
    envelope=rows[1]
    require(len(envelope)==6 and envelope[:2]==["envelope","ascii-tsv-lf"]
            and all(x.isdecimal() and len(x)<=5 for x in envelope[2:]),"invalid declared bounds")
    byte_limit,params_limit,min_samples,max_samples=map(int,envelope[2:])
    require(0<byte_limit<=65536 and 0<params_limit<=24 and 0<min_samples<=max_samples<=64,
            "unsupported declared bounds")
    require(rows[2]==["order","profile","model","parameter-rows","sample-ms-rows"] and
            rows[3]==["sample-grid","unsigned-ms","starts-at-zero","strictly-increasing","model-specific-limits"],
            "unexpected provider declaration order or clock")
    models={}
    current=None
    for row in rows[4:]:
        require(len(row)>=3,"invalid model declaration row")
        tag,name,*body=row
        ident(name)
        if tag=="model":
            require(len(body)==2 and body[1].isdecimal() and len(body[1])<=2
                    and int(body[1])<=params_limit and name not in models and len(models)<64,
                    "invalid model declaration")
            current={"model":name,"wire_schema":ident(body[0]),"required_parameters":[],
                     "required_rows":{},"provider_declarations":[],"observable_units":{}}
            models[name]=(int(body[1]),current)
            continue
        require(current and name==current["model"],"model declaration metadata out of order")
        if tag=="required-parameter":
            require(len(body)==3 and body[1:]==["finite-text-number","model-specific-bounds"],
                    "invalid parameter declaration")
            key=ident(body[0])
            require(key not in current["required_parameters"] and
                    len(current["required_parameters"])<params_limit,"duplicate or excessive parameter")
            current["required_parameters"].append(key)
        elif tag=="required-model-row":
            require(body==["posture","unspecified","before-samples"] and not current["required_rows"],
                    "unknown required model row")
            current["required_rows"]["posture"]="unspecified"
        elif tag=="requires-explicit-provider":
            require(len(body)==2 and body[0] in ENGINES and body[1]=="installed-driver-unchecked"
                    and body[0] not in current["provider_declarations"],"invalid provider declaration")
            current["provider_declarations"].append(body[0])
        elif tag=="model-scope":
            require(len(body)==1 and "model_scope" not in current,"duplicate model scope")
            current["model_scope"]=ident(body[0])
        elif tag=="control":
            require(len(body)==2 and "control" not in current,"duplicate control scope")
            current["control"]=[ident(x) for x in body]
        elif tag=="observation-projection":
            require(body==["observe-rows-after-parameters-before-samples"] and
                    "observation_projection" not in current,"invalid observation projection")
            current["observation_projection"]=True
        elif tag=="available-observation":
            require(len(body)==2 and current.get("observation_projection") and
                    re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9._%/^+-]{0,29}",body[1]) and ".." not in body[1],
                    "invalid observation declaration")
            key=ident(body[0])
            require(key not in current["observable_units"] and len(current["observable_units"])<24,
                    "duplicate or excessive observation")
            current["observable_units"][key]=body[1]
        else:
            raise ValueError("unrecognized model declaration row")
    require(models and all(n==len(model["required_parameters"]) for n,model in models.values()),
            "incomplete model parameters")
    require(requested is None or list(models)==[requested],"wrong model declaration")
    return {"schema":"simumonde-fictional-experiment-json-contract-v1",
            "source_wire_sha256":digest(raw),"declaration_only":True,"provider_installed":None,
            "native_executed":False,"clinical_validation":False,
            "syntax":{"wire_bytes":byte_limit,"maximum_parameters":params_limit,
                      "minimum_samples":min_samples,"maximum_samples":max_samples,
                      "clock":"increasing millisecond offsets starting at zero"},
            "models":[model for _,model in models.values()]}


def describe_input_families(raw, model_contract):
    """Offer only JSON routes both this client and the installed router declare."""
    require(type(raw) is bytes and 0<len(raw)<=32768 and raw.isascii()
            and raw.endswith(b"\n") and b"\r" not in raw,"invalid bounded router catalogue")
    rows=[row.split("\t") for row in raw[:-1].decode("ascii").split("\n")]
    require(3<=len(rows)<=128 and rows[0]==["simumonde-fictional-study-router-catalog-v1",ROUTER,
            "declared-only","no-model-executed"] and rows[-1]==["policy","explicit-route-only",
            "no-fallback","no-implicit-input-or-state-coupling"],"invalid installed router declaration")
    token=lambda s: bool(re.fullmatch(r"[a-z0-9][a-z0-9._-]{0,95}",s))
    engines={}
    inputs={}
    for row in rows[1:-1]:
        if len(row)==5 and row[0]=="engine":
            _,name,primary,scope,count=row
            require(not inputs and name not in engines and all(map(token,(name,primary,scope)))
                    and re.fullmatch(r"(?:0|[1-9][0-9]?)",count),"invalid engine declaration")
            engines[name]=(primary,int(count))
        elif len(row)==4 and row[0]=="input-family":
            _,name,wire,policy=row
            key=(name,wire)
            require(name in engines and token(wire) and token(policy)
                    and key not in inputs,"duplicate or unbound installed input family")
            inputs[key]=policy
        else:
            raise ValueError("unexpected installed catalogue row")
    family_models=[]
    for model in model_contract["models"]:
        allowed=model["provider_declarations"] or ENGINES
        candidates=[p for p in ENGINES if p in allowed
                    and engines.get(p,("",0))[0]=="simumonde-fictional-experiment-v1"]
        family_models.append({**model,"json_route_candidates":candidates})
    families=[{"schema":SCHEMA,"wire_schema":"simumonde-fictional-experiment-v1",
               "request_preflight_required":True,"models":family_models}]
    for schema,wire,policy,providers in (
        (PANEL_SCHEMA,PANEL_WIRE,"fictional-panel-matched-within-profile-only",ENGINES),
        (COMPARISON_SCHEMA,COMPARISON_WIRE,"matched-independent-runs",("pulse-4.4.0",)),
        (TIMING_SCHEMA,TIMING_WIRE,TIMING_POLICY,("pulse-4.4.0",)),
        (TIMING_PANEL_SCHEMA,TIMING_PANEL_WIRE,TIMING_PANEL_POLICY,("pulse-4.4.0",)),
        (TIMING_TRAJECTORY_SCHEMA,TIMING_TRAJECTORY_WIRE,TIMING_TRAJECTORY_POLICY,("pulse-4.4.0",)),
    ):
        accepted=[{"engine":p,"local_run_worker_counts":[1,2,4] if p=="pulse-4.4.0"
                   and schema==PANEL_SCHEMA else [1]} for p in providers if inputs.get((p,wire))==policy]
        if accepted:
            families.append({"schema":schema,"wire_schema":wire,"installed_policy":policy,
                             "request_preflight_required":True,"providers":accepted})
    return {"schema":"simumonde-fictional-json-input-catalogue-v1",
            "router_catalogue_sha256":digest(raw),"model_declaration_sha256":model_contract["source_wire_sha256"],
            "families":families,"request_byte_limit":LIMIT,"provider_installed":None,
            "declaration_only":True,"native_executed":False,"clinical_validation":False,
            "provider_fallback":False}


def load_router():
    path=Path(__file__).with_name("run-local-study-kit.py")
    spec=importlib.util.spec_from_file_location("_p01_json_local_router",path)
    module=importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def inspect_args(args):
    require(not any(getattr(args,key,None) is not None for key in BATCH_AUDIT_INPUTS),
            "receipt paths are for offline batch audit only")
    chosen=[getattr(args,key) is not None for key in OPERATORS]
    has_kit=(args.kit is not None,args.kit_sha256 is not None,args.expect_revision is not None)
    workers=getattr(args,"panel_workers",None)
    batch_pin=getattr(args,"expect_batch_plan_sha256",None)
    require((args.action=="run-batch")== (batch_pin is not None)
            and (batch_pin is None or DIGEST.fullmatch(batch_pin)),
            "run-batch requires an exact reviewed preflight SHA-256")
    require(workers is None or (type(workers) is int and workers in (2,3,4) and args.action=="run"),
            "panel workers require explicit run")
    if args.action in ("describe","describe-schemas"):
        require(not any(chosen) and all(has_kit) and args.document is None and args.document_sha256 is None,
                "describe needs a verified kit and accepts no document or provider paths")
        if args.model is not None:
            require(args.action=="describe","model filter belongs to the single-model declaration")
            ident(args.model)
        return
    require(getattr(args,"model",None) is None and args.document is not None,
            "a document is required; model filter is only for describe")
    if args.action in ("compile","compile-batch"):
        require(not any(chosen) and not any(has_kit),"compile accepts no execution or kit arguments")
    else:
        require(all(has_kit) and args.document_sha256 is not None,
                "check or run requires exact kit and document digests")
        require(any(chosen)==(args.action in ("run","run-conditioned-panel","run-batch")),
                "check cannot accept native inputs; run needs an explicit provider setup")


def read_authored(args):
    inspect_args(args)
    require(args.document.is_file(),"expected one local JSON document")
    with args.document.open("rb") as source:
        raw=source.read(LIMIT+1)
    if args.document_sha256 is not None:
        require(DIGEST.fullmatch(args.document_sha256) and digest(raw)==args.document_sha256,
                "JSON document does not match the caller's expected digest")
    return raw


def document(args):
    raw=read_authored(args)
    compiled=compile_request(raw)
    workers=getattr(args,"panel_workers",None)
    if workers is not None:
        wire=TIMING_TRAJECTORY_WIRE if workers==3 else PANEL_WIRE
        require(compiled.split(b"\n",4)[1:4]==
                [b"engine\tpulse-4.4.0",b"",wire.encode("ascii")],
                "panel workers require a fictional Pulse panel")
    return raw,compiled


def check_comparison_output(raw,receipt,executed):
    import math
    document=json.loads(raw)
    frontier=comparison_frontier(*[[(x["offset_ms"],x["level"]) for x in document[arm]]
                                   for arm in ("reference","alternate")])
    grid=document["sample_ms"]
    output=receipt["rendered_output"]
    require(type(output) is str and output.isascii() and output.endswith("\n")
            and "\r" not in output and 0<len(output)<=32768
            and digest(output.encode("ascii"))==receipt["output_sha256"],
            "comparison receipt does not bind the recorded observations")
    route,*body=[x.split("\t") for x in output[:-1].split("\n")]
    require(len(route)==5 and route[:2]==["simumonde-fictional-study-route-v1","pulse-4.4.0"]
            and route[3:]==["native-result" if executed else "contract-only-not-executed",
                            "no-fallback-no-coupling"],"invalid installed comparison route")
    if not executed:
        require(body==[["simumonde-request-check-v1","pulse-4.4.0","conditioned-comparison",
                        "contract-only","not-executed"]],"installed contract did not confirm comparison")
        return
    require(len(body)==len(grid)+1,"comparison result did not cover the authored sample grid")
    head,*pairs=body
    require(len(head)==7 and head[:3]==["simumonde-comparison-v1","pulse-4.4.0","4.4.0"]
            and bool(re.fullmatch(r"[a-zA-Z0-9._+\-]{1,63}",head[3]))
            and head[4:]==[str(frontier),str(len(grid)),"observed-prefix-exact"],
            "comparison result disagrees with the authored frontier")
    for at,row in zip(grid,pairs,strict=True):
        require(len(row)==8 and row[:2]==["pair",str(at)],"comparison result changed the authored clock")
        require(all(re.fullmatch(r"-?[0-9]{1,20}(?:\.[0-9]{1,20})?(?:e[+-]?[0-9]{1,3})?",x)
                    and math.isfinite(float(x)) for x in row[2:]),"invalid finite comparison observations")
        require(at>frontier or row[2:5]==row[5:8],"recorded observations disagree before the control change")


def check_timing_output(raw,receipt,executed):
    doc=json.loads(raw)
    early,late=doc["withdrawal_ms"]
    grid=doc["sample_ms"]
    body=receipt["rendered_output"]
    require(type(body) is str and 0<len(body)<=32768 and body.isascii() and body.endswith("\n")
            and "\r" not in body and digest(body.encode("ascii"))==receipt["output_sha256"],
            "timing receipt does not bind the recorded observations")
    route,*rows=[line.split("\t") for line in body[:-1].split("\n")]
    require(len(route)==5 and route[:2]==["simumonde-fictional-study-route-v1","pulse-4.4.0"]
            and route[3:]==["native-result" if executed else "contract-only-not-executed",
                            "no-fallback-no-coupling"],"invalid installed timing route")
    boundaries=[str(early),str(late),str(len(grid))]
    if not executed:
        require(rows==[["simumonde-fictional-copd-timing-preflight-v1","pulse-4.4.0",*boundaries,
                        "no-model-executed"]],"installed contract did not confirm both withdrawal boundaries")
        return
    expected=[(arm,at) for arm in ("pulse-default-virtual-support-v1","pulse-alternate-virtual-support-v1")
              for at in grid if at>early]
    require(len(rows)==2+len(expected)
            and rows[0]==["simumonde-api-fictional-copd-timing-pair-v1","pulse-4.4.0",*boundaries,
                          "no-ranking","clinical-use-unsupported"]
            and rows[1]==["columns","preset","offset-ms","observation-phase","oxygen-fraction-late-minus-early"],
            "installed timing result did not cover the authored comparison")
    for row,(arm,at) in zip(rows[2:],expected,strict=True):
        phase="early-withdrawn-only" if at<=late else "both-withdrawn"
        require(len(row)==5 and row[:4]==["contrast",arm,str(at),phase],
                "timing result changed the authored clock, symbol or observation phase")
        value=row[4]
        require(len(value)<=330 and re.fullmatch(r"-?(?:0|1)(?:\.[0-9]+)?",value)
                and -1<=Decimal(value)<=1,"invalid finite timing contrast")



def check_timing_panel_output(raw,receipt,executed):
    doc=json.loads(raw)
    trajectory=doc["schema"]==TIMING_TRAJECTORY_SCHEMA
    grid=doc["sample_ms"]
    early,late=doc["withdrawal_ms"]
    body=receipt["rendered_output"]
    require(type(body) is str and 0<len(body)<=32768 and body.isascii() and body.endswith("\n")
            and "\r" not in body and digest(body.encode("ascii"))==receipt["output_sha256"],
            "timing-panel receipt does not bind the recorded observations")
    route,*rows=[line.split("\t") for line in body[:-1].split("\n")]
    require(len(route)==5 and route[:2]==["simumonde-fictional-study-route-v1","pulse-4.4.0"]
            and route[3:]==["native-result" if executed else "contract-only-not-executed",
                            "no-fallback-no-coupling"],"invalid installed timing-panel route")
    boundaries=[str(early),str(late),str(len(grid))]
    if not executed:
        tag=("simumonde-fictional-copd-timing-panel-trajectory-preflight-v2" if trajectory
             else "simumonde-fictional-copd-timing-panel-preflight-v1")
        require(rows==[[tag,"pulse-4.4.0","2",
                        *boundaries,"no-model-executed"]],"installed contract did not confirm both subjects")
        return
    expected=[(subject["label"],arm,at) for subject in doc["subjects"]
              for arm in ("pulse-default-virtual-support-v1","pulse-alternate-virtual-support-v1")
              for at in grid if at>early]
    tag=("simumonde-api-fictional-copd-timing-panel-trajectory-v2" if trajectory
         else "simumonde-api-fictional-copd-timing-panel-v1")
    split=2+len(expected)
    tail=1+len(doc["subjects"])*3*len(grid)*2 if trajectory else 0
    require(len(rows)==split+tail and len(rows[0])==9
            and rows[0][:2]==[tag,"pulse-4.4.0"]
            and re.fullmatch(r"[a-zA-Z0-9._+\-]{1,63}",rows[0][2])
            and re.fullmatch(r"[1-9][0-9]{0,2}",rows[0][3])
            and rows[0][4:]==[*boundaries,"no-ranking","clinical-use-unsupported"]
            and rows[1]==["columns","subject","preset","offset-ms","observation-phase",
                          "oxygen-fraction-late-minus-early"],
            "installed timing-panel result does not cover the authored comparison")
    step=int(rows[0][3])
    require(all(at%step==0 for at in grid),"native timing step does not fit the authored grid")
    contrasts={}
    for row,(label,arm,at) in zip(rows[2:split],expected,strict=True):
        phase="early-withdrawn-only" if at<=late else "both-withdrawn"
        require(len(row)==6 and row[:5]==["contrast",label,arm,str(at),phase],
                "timing-panel result changed the subject, clock, symbol or phase")
        value=row[5]
        require(len(value)<=330 and re.fullmatch(r"-?(?:0|1)(?:\.[0-9]+)?",value)
                and -1<=Decimal(value)<=1,"invalid finite timing-panel contrast")
        contrasts[label,arm,at]=float(value)
    if trajectory:
        check_timing_trajectory_samples(doc,rows[split:],contrasts)


def check_timing_trajectory_samples(doc,rows,contrasts):
    require(rows[0]==["columns","subject","preset","schedule","offset-ms","native-clock-s",
                     "modeled-selection","heart-per-min","breaths-per-min","tidal-volume-ml",
                     "expiratory-resistance-cmH2O.s/L","oxygen-saturation-fraction"],
            "invalid installed trajectory columns")
    early,late=doc["withdrawal_ms"]
    start=doc["selection_start_ms"]
    reference="no-support"
    presets=(reference,"pulse-default-virtual-support-v1","pulse-alternate-virtual-support-v1")
    expected=((subject["label"],arm,at) for subject in doc["subjects"]
              for arm in presets for at in doc["sample_ms"])

    def finite(token):
        require(len(token)<=330 and re.fullmatch(r"-?(?:0|[1-9][0-9]*)(?:\.[0-9]+)?",token),
                "invalid observation number")
        value=float(token)
        require(math.isfinite(value),"nonfinite trajectory observation")
        return value

    clocks={}
    for (x,y),(label,arm,at) in zip(zip(rows[1::2],rows[2::2],strict=True),expected,strict=True):
        vals=[]
        for row,schedule,end in ((x,"early",early),(y,"late",late)):
            require(len(row)==12 and row[:5]==["sample",label,arm,schedule,str(at)],
                    "trajectory observation changed the subject, arm, schedule or clock")
            clock=finite(row[5])
            require(clock>=0 and clock==clocks.setdefault((label,at),clock)
                    and abs(clock-clocks[label,0]-at/1000)<=1e-6,
                    "inconsistent native trajectory clock")
            selected=arm if start<at<=end else reference
            require(row[6]==selected,"trajectory observation changed the modeled selection")
            values=tuple(map(finite,row[7:]))
            require(0<=values[-1]<=1,"oxygen saturation fraction out of range")
            vals.append(values)
        if arm==reference or at<=early:
            require(vals[0]==vals[1],"matched observations diverge before withdrawal")
        else:
            require(vals[1][-1]-vals[0][-1]==contrasts[label,arm,at],
                    "trajectory observations do not reproduce the reported contrast")


def dispatch(args,raw,compiled):
    router=load_router()
    with tempfile.TemporaryDirectory(prefix="simumonde-json-local-experiment-") as work:
        request=Path(work)/"authored.tsv"
        with request.open("xb") as file:
            file.write(compiled)
        workers=getattr(args,"panel_workers",None)
        inner=SimpleNamespace(kit=args.kit,kit_sha256=args.kit_sha256,expect_revision=args.expect_revision,
            request=request,execute=args.action=="run",panel_two_workers=workers==2,
            panel_four_workers=workers==4,timing_three_workers=workers==3,**{key:getattr(args,key) for key in OPERATORS})
        receipt=router.run(inner)
    engine=compiled.split(b"\n",2)[1].split(b"\t",1)[1].decode("ascii")
    require(receipt["selected_engine"]==engine and receipt["request_sha256"]==digest(compiled)
            and receipt["native_executed"] is (args.action=="run") and receipt["clinical_validation"] is False
            and receipt["delivery_authorized"] is False and receipt["state_coupling"] is False,
            "verified local router result did not match the compiled experiment")
    if compiled.split(b"\n",4)[3]==COMPARISON_WIRE.encode("ascii"):
        check_comparison_output(raw,receipt,args.action=="run")
    if compiled.split(b"\n",4)[3]==TIMING_WIRE.encode("ascii"):
        check_timing_output(raw,receipt,args.action=="run")
    if compiled.split(b"\n",4)[3] in (TIMING_PANEL_WIRE.encode("ascii"),TIMING_TRAJECTORY_WIRE.encode("ascii")):
        check_timing_panel_output(raw,receipt,args.action=="run")
    return router.KIT.canonical({"schema":"simumonde-fictional-experiment-json-result-v1","action":args.action,
        "document_sha256":digest(raw),"compiled_request_sha256":digest(compiled),"receipt":receipt})


def route_batch_case(args, job, execute):
    label,body,compiled,model=job
    provider={key:getattr(args,key) if execute else None for key in OPERATORS}
    inner=SimpleNamespace(action="run" if execute else "check",kit=args.kit,
        kit_sha256=args.kit_sha256,expect_revision=args.expect_revision,panel_workers=None,**provider)
    article=json.loads(dispatch(inner,body,compiled))
    receipt=article["receipt"]
    output=receipt["rendered_output"]
    require(type(output) is str and output.isascii() and output.endswith("\n")
            and 0<len(output)<=32768 and digest(output.encode("ascii"))==receipt["output_sha256"],
            "batch receipt does not match the recorded output")
    header=output.split("\n",1)[0].split("\t")
    require(len(header)==5 and header[0]=="simumonde-fictional-study-route-v1"
            and header[1]==receipt["selected_engine"] and header[4]=="no-fallback-no-coupling"
            and header[3]==("native-result" if execute else "contract-only-not-executed"),
            "unexpected batch route contract")
    require(receipt["revision"]==args.expect_revision and receipt["kit_sha256"]==args.kit_sha256
            and all(type(receipt[k]) is str and DIGEST.fullmatch(receipt[k]) for k in BATCH_INSTALLATION[1:])
            and (receipt["provider_identity"] is not None if execute else receipt["provider_identity"] is None),
            "batch receipt did not match the pinned installed runtime")
    return {"label":label,"model":model,"route":header[2],"input_sha256":digest(body),
            "request_sha256":digest(compiled),"receipt":receipt}


def preflight_batch(args, raw, *, compiled=None):
    engine,jobs=batch_jobs(raw) if compiled is None else compiled
    cases=[route_batch_case(args,job,False) for job in jobs]
    install={k:cases[0]["receipt"][k] for k in BATCH_INSTALLATION}
    require(all(row["receipt"]["selected_engine"]==engine
                and all(row["receipt"][k]==install[k] for k in BATCH_INSTALLATION) for row in cases),
            "batch preflight must use one exact installed runtime and provider")
    return {"schema":BATCH_PLAN,"document_sha256":digest(raw),"engine":engine,
            "installation":install,"native_executed":False,"state_coupling":False,
            "clinical_validation":False,"delivery_authorized":False,
            "cases":[{k:row[k] for k in ("label","model","route","input_sha256","request_sha256")} |
                     {"preflight_output_sha256": row["receipt"]["output_sha256"]} for row in cases]}


def execute_batch(args, raw):
    compiled=batch_jobs(raw)
    plan=preflight_batch(args,raw,compiled=compiled)
    approved=digest(canonical_batch(plan))
    require(DIGEST.fullmatch(args.expect_batch_plan_sha256)
            and hmac.compare_digest(approved,args.expect_batch_plan_sha256),
            "batch no longer matches the reviewed installed preflight")
    completed=[]
    identity=None
    for job,expected in zip(compiled[1],plan["cases"],strict=True):
        # Each router call executes in an independent working directory with
        # its own provider instance. No branch lends a state to another.
        res=route_batch_case(args,job,True)
        receipt=res["receipt"]
        require(all(res[k]==expected[k] for k in ("label","model","route","input_sha256","request_sha256"))
                and receipt["selected_engine"]==plan["engine"]
                and all(receipt[k]==plan["installation"][k] for k in BATCH_INSTALLATION),
                "batch route or installed runtime changed after preflight")
        if identity is None:
            identity=receipt["provider_identity"]
        require(type(identity) is dict and identity==receipt["provider_identity"],
                "batch used different native provider identities")
        completed.append(res)
    # No result is published until all receipts agree. This does not undo
    # already completed isolated computations if a later case fails.
    return canonical_batch({"schema":"simumonde-fictional-experiment-batch-result-v1",
                            "review_sha256":approved,"document_sha256":plan["document_sha256"],
                            "installation":plan["installation"],"engine":plan["engine"],
                            "cases":completed,"native_executed":True,
                            "state_coupling":False,"clinical_validation":False,
                            "delivery_authorized":False})


def bounded_batch_record(body, size):
    require(type(body) is bytes and 0<len(body)<=size and body.isascii(),"invalid bounded batch record")
    record=json.loads(body,object_pairs_hook=unique,parse_constant=nonstandard_number)
    require(type(record) is dict and canonical_batch(record)==body,"noncanonical batch record")
    return record


def audit_batch_receipts(document_bytes, plan_bytes, result_bytes):
    """Match recorded bytes to a reviewed set of fictional requests, without running a provider."""
    engine,jobs=batch_jobs(document_bytes)
    plan=bounded_batch_record(plan_bytes,65536)
    result=bounded_batch_record(result_bytes,262144)
    installation=plan.get("installation")
    require(type(installation) is dict and set(installation)==set(BATCH_INSTALLATION)
            and type(installation["revision"]) is str and re.fullmatch(r"[a-f0-9]{40}",installation["revision"])
            and all(type(installation[k]) is str and DIGEST.fullmatch(installation[k]) for k in BATCH_INSTALLATION[1:]),
            "invalid installed identity in batch plan")
    both={"document_sha256":digest(document_bytes),"engine":engine,"installation":installation,
          "state_coupling":False,"clinical_validation":False,"delivery_authorized":False}
    require(set(plan)==set(both)|{"schema","native_executed","cases"}
            and all(plan[k] is False if v is False else plan[k]==v for k,v in both.items())
            and plan["schema"]==BATCH_PLAN and plan["native_executed"] is False,
            "batch plan does not match the authored document")
    require(set(result)==set(both)|{"schema","native_executed","review_sha256","cases"}
            and all(result[k] is False if v is False else result[k]==v for k,v in both.items())
            and result["schema"]=="simumonde-fictional-experiment-batch-result-v1"
            and result["native_executed"] is True and result["review_sha256"]==digest(plan_bytes),
            "batch result does not match the exact preflight")
    require(type(plan["cases"]) is list and type(result["cases"]) is list
            and len(plan["cases"])==len(result["cases"])==len(jobs),"batch must have exactly the authored cases")
    companion=Path(__file__).with_name("compare-local-study-receipts.py")
    spec=importlib.util.spec_from_file_location("_p01_batch_receipt_comparison",companion)
    compare=importlib.util.module_from_spec(spec)
    spec.loader.exec_module(compare)
    first_identity=None
    verified=[]
    for job,preflight,row in zip(jobs,plan["cases"],result["cases"],strict=True):
        label,body,request,model=job
        bound={"label":label,"model":model,"input_sha256":digest(body),"request_sha256":digest(request)}
        require(type(preflight) is dict and set(preflight)==set(bound)|{"route","preflight_output_sha256"}
                and all(preflight[k]==v for k,v in bound.items())
                and type(preflight["preflight_output_sha256"]) is str
                and DIGEST.fullmatch(preflight["preflight_output_sha256"]),
                "batch case does not match its planned request")
        require(type(row) is dict and set(row)==set(bound)|{"route","receipt"}
                and all(row[k]==v for k,v in bound.items()) and row["route"]==preflight["route"],
                "batch case receipt was omitted or substituted")
        receipt=compare.checked(canonical_batch(row["receipt"]))
        route=receipt["rendered_output"].split("\n",1)[0].split("\t")[2]
        require(receipt["selected_engine"]==engine and receipt["request_sha256"]==bound["request_sha256"]
                and route==row["route"] and all(receipt[k]==installation[k] for k in BATCH_INSTALLATION),
                "case output is not bound to the reviewed installed route")
        if first_identity is None:
            first_identity=receipt["provider_identity"]
        require(first_identity==receipt["provider_identity"],"batch receipts contain different provider identities")
        verified.append(bound|{"route":route,"output_sha256":receipt["output_sha256"]})
    return {"schema":"simumonde-fictional-experiment-batch-audit-v1","document_sha256":both["document_sha256"],
            "review_sha256":digest(plan_bytes),"result_sha256":digest(result_bytes),
            "engine":engine,"installation":installation,"provider_identity":first_identity,"cases":verified,
            "bytes_match_review":True,"executed_by_auditor":False,"authenticity_established":False,
            "independent_execution_established":False,"clinical_validation":False}


def compare_batch_receipts(document_bytes, plan_bytes, left, right):
    a=audit_batch_receipts(document_bytes,plan_bytes,left)
    b=audit_batch_receipts(document_bytes,plan_bytes,right)
    require(a["provider_identity"]==b["provider_identity"],
            "the two batch receipts used different provider identities")
    rows=[]
    for aa,bb in zip(a["cases"],b["cases"],strict=True):
        rows.append({"label":aa["label"],"model":aa["model"],
                     "request_sha256":aa["request_sha256"],
                     "output_sha256":[aa["output_sha256"],bb["output_sha256"]],
                     "exact_output_match":aa["output_sha256"]==bb["output_sha256"]})
    return {"schema":"simumonde-fictional-experiment-batch-repeat-v1",
            "review_sha256":a["review_sha256"],"engine":a["engine"],
            "provider_identity":a["provider_identity"],"cases":rows,
            "result_sha256":[a["result_sha256"],b["result_sha256"]],
            "exact_output_match":all(r["exact_output_match"] for r in rows),
            "same_record_bytes":left==right,"authenticity_established":False,
            "independent_execution_established":False,"clinical_validation":False}


def read_pinned_batch_file(path, expected, limit):
    require(path is not None and type(expected) is str and DIGEST.fullmatch(expected),
            "offline batch audit requires independently obtained SHA-256 values")
    before=path.lstat()
    require(stat.S_ISREG(before.st_mode),"offline batch audit requires regular files")
    flags=os.O_RDONLY | getattr(os,"O_NOFOLLOW",0) | getattr(os,"O_NONBLOCK",0) | getattr(os,"O_BINARY",0)
    with os.fdopen(os.open(path,flags),"rb") as stream:
        opened=os.fstat(stream.fileno())
        require(stat.S_ISREG(opened.st_mode) and os.path.samestat(before,opened)
                and 0<opened.st_size<=limit,"batch audit file is unavailable or unbounded")
        raw=stream.read(limit+1)
    require(len(raw)==opened.st_size and hmac.compare_digest(digest(raw),expected),
            "batch audit file does not match the caller's expected digest")
    return raw


def offline_batch_audit(args):
    repeat=args.action=="compare-batch"
    require(args.model is args.panel_workers is args.expect_batch_plan_sha256 is None
            and args.kit is args.kit_sha256 is args.expect_revision is None
            and not any(getattr(args,k) is not None for k in OPERATORS)
            and (args.batch_repeat is not None)==(args.batch_repeat_sha256 is not None)==repeat,
            "offline batch audit does not accept a kit, provider or run parameters")
    authored=read_pinned_batch_file(args.document,args.document_sha256,LIMIT)
    plan=read_pinned_batch_file(args.batch_plan,args.batch_plan_sha256,65536)
    receipt=read_pinned_batch_file(args.batch_receipt,args.batch_receipt_sha256,262144)
    if repeat:
        right=read_pinned_batch_file(args.batch_repeat,args.batch_repeat_sha256,262144)
        report=compare_batch_receipts(authored,plan,receipt,right)
        return report,0 if report["exact_output_match"] else 1
    return audit_batch_receipts(authored,plan,receipt),0


def dispatch_conditioned_panel(args,raw):
    from concurrent.futures import ThreadPoolExecutor

    jobs=conditioned_panel_documents(raw)
    execute=args.action=="run-conditioned-panel"
    options={key:None for key in OPERATORS}
    base=dict(kit=args.kit,kit_sha256=args.kit_sha256,expect_revision=args.expect_revision,
              panel_workers=None)
    def run_job(job,execute):
        label,body,wire=job
        operator={key:getattr(args,key) for key in OPERATORS} if execute else options
        result=json.loads(dispatch(SimpleNamespace(action="run" if execute else "check",
                                                  **base,**operator),body,wire))
        return {"label":label,"input_sha256":digest(body),"request_sha256":digest(wire),
                "result":result}
    # Check every input in the installed kit before entering any native process.
    dry=[run_job(job,False) for job in jobs]
    if execute:
        # Exactly two independent launches, each with its own staged working directory.
        with ThreadPoolExecutor(max_workers=2) as pool:
            result=list(pool.map(lambda job: run_job(job,True),jobs))
    else:
        result=dry
    for before,after in zip(dry,result,strict=True):
        a,b=before["result"]["receipt"],after["result"]["receipt"]
        require(all(a[key]==b[key] for key in ("kit_sha256","program_sha256","runtime_sha256",
                                              "revision","request_sha256","selected_engine")),
                "panel result no longer matches the installed preflight")
    router=load_router()
    return router.KIT.canonical({"schema":"simumonde-fictional-conditioned-panel-result-v1",
        "document_sha256":digest(raw), "engine":"pulse-4.4.0", "rows":result,
        "native_executed":execute,"cross_profile_state_coupling":False,
        "clinical_validation":False,"delivery_authorized":False})


def describe_installed(args):
    inspect_args(args)
    router=load_router()
    manifest,blobs=router.KIT.check_kit(args.kit,args.kit_sha256,args.expect_revision,with_router=True)
    runtime_sha=manifest["members"][router.KIT.ARCHIVE]["sha256"]
    with tempfile.TemporaryDirectory(prefix="simumonde-json-local-contract-") as work:
        root=Path(work)
        extracted=root/"kit"
        router.KIT.extract_fresh(extracted,blobs)
        verified,files=router.INSTALL.VERIFY.verified_archive(
            extracted/router.KIT.ARCHIVE,runtime_sha,args.expect_revision,router.INSTALL.VERIFY.host_libc())
        installed=root/"installed"
        router.INSTALL.FORMAT.write_members(installed,files,router.INSTALL.PACKAGE.PROGRAM)
        command=["experiment-contract"]
        if args.model is not None:
            command.append(args.model)
        binary=installed/router.INSTALL.PACKAGE.PROGRAM
        raw=router.invoke(binary,command,None,root)
        contract=describe_contract(raw,args.model)
        if args.action=="describe-schemas":
            catalogue=router.invoke(binary,["local-study-catalog"],None,root)
            contract=describe_input_families(catalogue,contract)
    return router.KIT.canonical({**contract,"kit_sha256":args.kit_sha256,
        "program_sha256":verified["executable_sha256"],"revision":manifest["revision"]})


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action",choices=("describe","describe-schemas","compile","compile-batch","check-batch","run-batch","audit-batch","compare-batch","check","run",
                                         "check-conditioned-panel","run-conditioned-panel"))
    parser.add_argument("document",type=Path,nargs="?")
    parser.add_argument("--model")
    parser.add_argument("--panel-workers",type=int,choices=(2,3,4),
                        help="two/four isolated exercise workers, or three fictional timing trajectory workers")
    parser.add_argument("--document-sha256")
    parser.add_argument("--expect-batch-plan-sha256")
    for key in ("batch-plan","batch-receipt","batch-repeat"):
        parser.add_argument("--"+key,type=Path)
        parser.add_argument("--"+key+"-sha256")
    parser.add_argument("--kit",type=Path)
    parser.add_argument("--kit-sha256")
    parser.add_argument("--expect-revision")
    for option in ("provider-runtime","provider-data","biogears-libdir"):
        parser.add_argument("--"+option,type=Path)
    for option in ("provider-runtime-sha256","provider-data-sha256"):
        parser.add_argument("--"+option)
    args=parser.parse_args()
    status=0
    try:
        if args.action in ("audit-batch","compare-batch"):
            report,status=offline_batch_audit(args)
            result=canonical_batch(report)
        elif args.action in ("describe","describe-schemas"):
            result=describe_installed(args)
        elif args.action=="compile-batch":
            result=compile_batch(read_authored(args))
        elif args.action=="check-batch":
            result=canonical_batch(preflight_batch(args,read_authored(args)))
        elif args.action=="run-batch":
            result=execute_batch(args,read_authored(args))
        elif args.action in ("check-conditioned-panel","run-conditioned-panel"):
            result=dispatch_conditioned_panel(args,read_authored(args))
        else:
            raw,compiled=document(args)
            result=compiled if args.action=="compile" else dispatch(args,raw,compiled)
    except (OSError,ValueError,TypeError,KeyError,RecursionError,subprocess.SubprocessError,zipfile.BadZipFile) as error:
        parser.exit(2,f"local structured experiment refused: {error}\n")
    sys.stdout.buffer.write(result)
    return status


if __name__=="__main__":
    raise SystemExit(main())
