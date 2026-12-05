#!/usr/bin/env python3
"""Check optional native exposure measurements, not clinical or dose advice."""
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
from pathlib import Path
import runpy
import struct
import sys
from tempfile import TemporaryDirectory

helpers=runpy.run_path(str(Path(__file__).with_name("verify-fluid-course.py")))
serve,execute,need,rows=(helpers[k] for k in ("serve","execute","need","rows"))
BOUNDARY="sample-before-fixture"


def bits(values):
    return [None if v=="-" else struct.pack(">d",float(v)) for v in values]


def check(pulse, root, bio, rust, profile, onset):
    timeline=("0","1000","2000","10000","30000","60000","120000","180000")
    payload=("\n".join(("simumonde-fictional-experiment-v1","\t".join(("profile",*profile)),
                       "model\tinhaled-exposure-study-v1",f"parameter\tfixture-ms\t{onset}",
                       *(f"sample-ms\t{t}" for t in timeline),""))).encode("ascii")
    with TemporaryDirectory() as work, ThreadPoolExecutor(max_workers=3) as pool:
        direct=[pool.submit(execute,[pulse,"--inhaled-exposure",root,*profile,arm,onset,*timeline],work)
                for arm in ("reference","fixture")]
        cli=pool.submit(execute,[rust,"request-stdin","run","pulse-4.4.0",pulse,root],work,payload)
        with serve(rust,pulse,root,bio,work,2,timeout=250) as send:
            ready=send("pulse-4.4.0/study-check",payload)
            need(ready==(200,b"simumonde-native-study-readiness-v1\tpulse-4.4.0\tinhaled-exposure\tinhaled-exposure\tnative-contract-verified\tno-model-executed\n"),
                 "configured fixture not recognized")
            status,actual=send("pulse-4.4.0/run",payload)
            need(status==200 and actual==cli.result(),"native HTTP and CLI differ")
    buf=rows(actual)
    need(buf[0]==["simumonde-api-inhaled-exposure-v1","pulse-4.4.0","5e29e5b","Albuterol",
                  onset,"20",BOUNDARY,"no-dosing-input","clinical-use-unsupported"]
         and buf[1][1:]==["plasma-concentration:ug/L","mass-in-blood:ug","mass-in-tissue:ug","missing=-"],
         "wrong exposure units or scope")
    parsed=[]
    for i,arm in enumerate(("reference","fixture")):
        trace=rows(direct[i].result())
        need(trace[0]==["simumonde-native-inhaled-exposure-v1","pulse-4.4.0","4.4.0","5e29e5b",
                        "Albuterol",arm,onset,"20",str(len(timeline)),BOUNDARY]
             and trace[-1]==["complete",timeline[-1],"no-fixture" if not i else "inhaler-observed",BOUNDARY],
             "wrong native receipt")
        markers=[row for row in trace if row[0]=="fixture"]
        need(markers==[["fixture",onset,"accepted" if i else "reference"]],"fixture receipt missing")
        n=len(timeline)
        arm_rows=buf[2+i*n:2+(i+1)*n]
        observations=[r for r in trace if r[0]=="observation"]
        need(len(arm_rows)==len(observations)==n and len(buf)==2+2*n,"missing observations")
        for t,native,api in zip(timeline,observations,arm_rows):
            need(len(native)==6 and len(api)==7 and native[:2]==["observation",t]
                 and api[:3]==["observation",arm,t] and bits(native[2:])==bits(api[3:]),
                 "disagreement with native concentration or compartment mass")
        parsed.append(arm_rows)
    reference,trial=parsed
    front=timeline.index(onset)+1
    need(all(bits(a[3:])==bits(b[3:]) for a,b in zip(reference[:front],trial[:front])),
         "unmatched initial reference")
    need(any("-" in r[4:] for r in reference),"unavailable observation witness was not exercised")
    need(all(any(row[j]!="-" and float(row[j])>0.0 for row in trial[front:]) for j in (4,5,6)),
         "missing native positive exposure signals")
    return {"profile":profile[0],"matched_native_api_rows":2*len(timeline),
            "digest":hashlib.sha256(actual).hexdigest()}


def main():
    pulse,root,bio,rust=(str(Path(x).resolve(strict=True)) for x in sys.argv[1:])
    cases=[check(pulse,root,bio,rust,("female","43","1.68","65"),"1000"),
           check(pulse,root,bio,rust,("male","39","1.76","72"),"2000")]
    print(json.dumps({"cases":cases,"matches_native":True,"http_equals_stdio":True,
                      "identical_pre_fixture":True,"missing_preserved":True,
                      "positive_plasma_blood_tissue_observed":True,"clinical_validation":False,
                      "scope":"pinned-fictional-inhaled-exposure-only"},sort_keys=True))


if __name__=="__main__":
    main()
