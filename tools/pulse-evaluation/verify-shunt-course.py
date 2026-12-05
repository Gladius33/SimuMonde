#!/usr/bin/env python3
"""Verify gas and circulation channels from a fictional native Pulse study."""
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
BOUNDARY="sample-before-action"


def bits(values):
    return [struct.pack(">d",float(v)) for v in values]


def check(pulse, root, bio, rust, profile, coefficient, onset):
    withdrawal="30000"
    timeline=("0","1000","2000","30000","40000","60000")
    request=("\n".join(("simumonde-fictional-experiment-v1","\t".join(("profile",*profile)),
                       "model\tpulmonary-shunt-window-v1",f"parameter\tonset-ms\t{onset}",
                       f"parameter\twithdrawal-ms\t{withdrawal}",f"parameter\tmodel-coefficient\t{coefficient}",
                       *(f"sample-ms\t{time}" for time in timeline),""))).encode("ascii")
    with TemporaryDirectory() as work, ThreadPoolExecutor(max_workers=3) as pool:
        direct=[pool.submit(execute,[pulse,"--shunt-course",root,*profile,
                                     onset,withdrawal,amount,*timeline],work)
                for amount in ("0",coefficient)]
        cli=pool.submit(execute,[rust,"request-stdin","run","pulse-4.4.0",pulse,root],work,request)
        with serve(rust,pulse,root,bio,work,2,timeout=240) as send:
            ready=send("pulse-4.4.0/study-check",request)
            need(ready==(200,b"simumonde-native-study-readiness-v1\tpulse-4.4.0\tshunt-course\tshunt-course\tnative-contract-verified\tno-model-executed\n"),
                 "matching native driver not recognized")
            status,actual=send("pulse-4.4.0/run",request)
            need(status==200 and actual==cli.result(),"native HTTP and CLI differ")
    buf=rows(actual)
    need(buf[0][:5]==["simumonde-api-shunt-course-v1","pulse-4.4.0","5e29e5b",onset,withdrawal]
         and bits(buf[0][5:6])==bits([coefficient])
         and buf[0][6:]==["20","model-coefficient-not-shunt-fraction","clinical-use-unsupported"]
         and buf[1][1:]==["oxygen-saturation:fraction","arterial-oxygen-partial-pressure:mmHg",
                          "venous-oxygen-partial-pressure:mmHg","arterial-carbon-dioxide-partial-pressure:mmHg",
                          "cardiac-output:L/min"],"wrong API gas-exchange contract")
    parsed=[]
    for i,(amount,label) in enumerate(zip(("0",coefficient),("reference","shunt-event"))):
        trace=rows(direct[i].result())
        need(trace[0][:6]==["simumonde-native-shunt-course-v1","pulse-4.4.0","4.4.0","5e29e5b",onset,withdrawal]
             and bits(trace[0][6:7])==bits([amount])
             and trace[0][7:]==["20",str(len(timeline)),BOUNDARY]
             and trace[-1]==["complete",timeline[-1],BOUNDARY],"wrong native receipt")
        markers=[row for row in trace if row[0]=="action"]
        need([a[1] for a in markers]==[onset,withdrawal]
             and bits([a[2] for a in markers])==bits([amount,"0"])
             and [a[3] for a in markers]==(["reference","reference"] if not i else ["applied","withdrawn"]),
             "wrong native action evidence")
        n=len(timeline)
        arm=buf[2+i*n:2+(i+1)*n]
        observations=[r for r in trace if r[0]=="observation"]
        need(len(arm)==len(observations)==n and len(buf)==2+2*n,"missing observations")
        for t,native,api in zip(timeline,observations,arm):
            need(len(native)==8 and len(api)==9 and native[:2]==["observation",t]
                 and api[:3]==["observation",label,t] and bits(native[2:])==bits(api[3:]),
                 "disagreement with native gas readings")
        parsed.append(arm)
    reference,event=parsed
    front=timeline.index(onset)+1
    need(all(bits(a[3:])==bits(b[3:]) for a,b in zip(reference[:front],event[:front])),
         "unmatched pre-action reference")
    stop=timeline.index(withdrawal)
    native_arterial_gap=float(event[stop][5])-float(reference[stop][5])
    tail_arterial_gap=float(event[-1][5])-float(reference[-1][5])
    native_cardiac_gap=float(event[stop][-1])-float(reference[stop][-1])
    need(native_arterial_gap<0 and native_cardiac_gap!=0
         and abs(tail_arterial_gap)<abs(native_arterial_gap),"unobserved gas and circulatory response")
    return {"profile":profile[0],"matched_native_api_rows":2*len(timeline),
            "arterial_mmHg_gap_at_withdrawal":native_arterial_gap,"residual_arterial_mmHg_gap":tail_arterial_gap,
            "cardiac_output_l_per_min_gap":native_cardiac_gap,"sha256":hashlib.sha256(actual).hexdigest()}


def main():
    pulse,root,bio,rust=(str(Path(x).resolve(strict=True)) for x in sys.argv[1:])
    cases=[check(pulse,root,bio,rust,("female","43","1.68","65"),"0.38","1000"),
           check(pulse,root,bio,rust,("male","39","1.76","72"),"0.31","2000")]
    print(json.dumps({"cases":cases,"matches_native":True,"http_equals_stdio":True,
                      "identical_pre_action":True,"distinct_gas_and_flow_readouts":True,
                      "withdrawal_observed":True,"clinical_validation":False,
                      "scope":"fictional-pulmonary-shunt-only"},sort_keys=True))


if __name__=="__main__":
    main()
