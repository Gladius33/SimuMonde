#!/usr/bin/env python3
"""Compare bounded fictional asthma traces without mixing vendor physiology."""
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
from pathlib import Path
import runpy
import struct
import sys
from tempfile import TemporaryDirectory

helpers = runpy.run_path(str(Path(__file__).with_name("verify-fluid-course.py")))
serve, execute, need, rows = (helpers[k] for k in ("serve", "execute", "need", "rows"))
MODELS = (("pulse-4.4.0","4.4.0","5e29e5b"),("biogears-8.2.0","8.2.0+1","4195c28b"))
BOUNDARY = "sample-before-action"


def bits(values):
    return [struct.pack(">d",float(v)) for v in values]


def check(pulse, root, bio, rust, profile, coefficient, onset):
    withdrawal = "20000"
    timeline = ("0","1000","2000","20000","30000","60000")
    request = ("\n".join(("simumonde-fictional-experiment-v1","\t".join(("profile",*profile)),
                         "model\tasthma-grid-v1",f"parameter\tonset-ms\t{onset}",
                         f"parameter\twithdrawal-ms\t{withdrawal}",
                         f"parameter\tmodel-coefficient\t{coefficient}",
                         *(f"sample-ms\t{time}" for time in timeline),""))).encode("ascii")
    with TemporaryDirectory() as work, ThreadPoolExecutor(max_workers=6) as pool:
        native = []
        rust_tasks = []
        locations = ((pulse,root),(bio,work))
        for (provider,_,_), (probe, home) in zip(MODELS,locations):
            args=[probe,"--asthma-grid",root] if provider==MODELS[0][0] else [probe,"--asthma-grid"]
            for amount in ("0", coefficient):
                folder=Path(work)/f"{provider}-{amount}"; folder.mkdir()
                native.append(pool.submit(execute,args+[*profile,onset,withdrawal,amount,*timeline],folder))
            rust_tasks.append(pool.submit(execute,[rust,"request-stdin","run",provider,probe,home],work,request))
        with serve(rust,pulse,root,bio,work,1,timeout=320) as send:
            status, received=send("independent/run",request)
            need(status==200,"independent HTTP run failed")
        results=[task.result() for task in rust_tasks]
        expected=b"simumonde-independent-local-http-v1\t2\tnot-combined\n"
        for (provider,_,_), result in zip(MODELS,results):
            expected+=f"provider\t{provider}\t{len(result)}\n".encode()+result
        need(received==expected,"combined response did not preserve independent CLI results")
    model_effects=[]
    by_engine={}
    for i, ((provider,version,rev), result) in enumerate(zip(MODELS,results)):
        buf=rows(result)
        need(buf[0][:5]==["simumonde-api-asthma-grid-v1",provider,rev,onset,withdrawal]
             and bits(buf[0][5:6])==bits([coefficient])
             and buf[0][6:]==["20","no-model-mixing","clinical-use-unsupported"]
             and buf[1][1]=="oxygen-saturation:fraction","wrong API contract")
        branches=[]
        for j, (amount,label) in enumerate(zip(("0",coefficient),("reference","asthma"))):
            trace=rows(native[2*i+j].result())
            need(trace[0][:6]==["simumonde-native-asthma-grid-v1",provider,version,rev,onset,withdrawal]
                 and bits(trace[0][6:7])==bits([amount])
                 and trace[0][7:]==["20",str(len(timeline)),BOUNDARY]
                 and trace[-1]==["complete",timeline[-1],BOUNDARY],"wrong native receipt")
            actions=[row for row in trace if row[0]=="action"]
            need(len(actions)==2 and actions[0][:2]==["action",onset]
                 and actions[1][:2]==["action",withdrawal]
                 and bits([actions[0][2],actions[1][2]])==bits([amount,"0"])
                 and [actions[0][3],actions[1][3]]==(["applied","withdrawn"] if j else ["reference","reference"]),
                 "wrong vendor action confirmation")
            n=len(timeline)
            branch=buf[2+j*n:2+(j+1)*n]
            observations=[r for r in trace if r[0]=="observation"]
            need(len(branch)==len(observations)==n and len(buf)==2+2*n,"missing rows")
            for t, direct, api in zip(timeline,observations,branch):
                need(direct[:2]==["observation",t] and api[:3]==["observation",label,t]
                     and len(direct)==7 and len(api)==8
                     and bits(direct[2:])==bits(api[3:]),"native API discrepancy")
            branches.append(branch)
        start=timeline.index(onset)+1
        need(all(bits(a[3:])==bits(b[3:]) for a,b in zip(branches[0][:start],branches[1][:start])),
             "prefix comparison did not match its own reference")
        effects=[[float(b)-float(a) for a,b in zip(left[4:],right[4:])]
                 for left,right in zip(branches[0][start:],branches[1][start:])]
        need(any(any(v!=0 for v in row) for row in effects),"engine showed no observed effect")
        model_effects.append(effects)
        by_engine[provider]=2*len(timeline)
    need(model_effects[0]!=model_effects[1],"no observed difference between model-local responses")
    return {"profile":profile[0],"observations_by_engine":by_engine,"matched_native_api_rows":sum(by_engine.values()),
            "response_sha256":hashlib.sha256(received).hexdigest()}


def main():
    pulse, root, bio, rust=(str(Path(x).resolve(strict=True)) for x in sys.argv[1:])
    cases=[check(pulse,root,bio,rust,("female","43","1.68","65"),"0.33","1000"),
           check(pulse,root,bio,rust,("male","39","1.76","72"),"0.38","2000")]
    print(json.dumps({"cases":cases,"matches_native":True,"http_equals_stdio":True,
                      "identical_pre_action_within_engine":True,"native_model_differences_observed":True,
                      "models_not_combined":True,"clinical_validation":False,
                      "scope":"fictional-asthma-engine-comparison-only"},sort_keys=True))


if __name__=="__main__":
    main()
