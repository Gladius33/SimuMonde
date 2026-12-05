#!/usr/bin/env python3
"""Compare native thermal observations and a qualitative heat-transfer check."""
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
BOUNDARY="sample-before-ambient-change"


def bits(values):
    return [struct.pack(">d",float(v)) for v in values]


def check(pulse, root, bio, rust, profile, delta):
    begin,end="1000","30000"
    timeline=("0","1000","10000","30000","40000","60000")
    request=("\n".join(("simumonde-fictional-experiment-v1","\t".join(("profile",*profile)),
                       "model\tambient-temperature-course-v1",f"parameter\tonset-ms\t{begin}",
                       f"parameter\treturn-ms\t{end}",f"parameter\tambient-delta-degc\t{delta}",
                       *(f"sample-ms\t{t}" for t in timeline),""))).encode("ascii")
    with TemporaryDirectory() as work, ThreadPoolExecutor(max_workers=3) as pool:
        with serve(rust,pulse,root,bio,work,2,timeout=250) as send:
            status, declared=send("pulse-4.4.0/check",request)
            need(status==200 and b"selected\tconvective-heat-loss\tW\n" in declared,"wrong preflight")
            direct=[pool.submit(execute,[pulse,"--ambient-course",root,*profile,begin,end,offset,*timeline],work)
                    for offset in ("0",delta)]
            cli=pool.submit(execute,[rust,"request-stdin","run","pulse-4.4.0",pulse,root],work,request)
            status,actual=send("pulse-4.4.0/run",request)
            need(status==200 and actual==cli.result(),"native HTTP and CLI differ")
    buf=rows(actual)
    need(buf[0][:5]==["simumonde-api-ambient-course-v1","pulse-4.4.0","5e29e5b",begin,end]
         and bits(buf[0][5:6])==bits([delta])
         and buf[0][6:]==["20","restored-ambient-only","clinical-use-unsupported"]
         and buf[1][1:]==["ambient-temperature:degC","core-temperature:degC","skin-temperature:degC",
                          "convective-heat-loss:W"],"wrong thermal output contract")
    parsed=[]
    for i,(driver,label) in enumerate(zip(("0",delta),("reference","ambient-stimulus"))):
        trace=rows(direct[i].result())
        need(trace[0][:6]==["simumonde-native-ambient-course-v1","pulse-4.4.0","4.4.0","5e29e5b",begin,end]
             and bits(trace[0][6:7])==bits([driver]) and trace[0][8:]==["20",str(len(timeline)),BOUNDARY]
             and trace[-1]==["complete",timeline[-1],BOUNDARY],"wrong native receipt")
        base=float(trace[0][7])
        action=[row for row in trace if row[0]=="ambient-action"]
        need([r[1] for r in action]==[begin,end]
             and bits([r[2] for r in action])==bits([base+float(driver),base])
             and [r[3] for r in action]==(["reference","reference"] if not i else ["applied","restored-ambient-only"]),
             "wrong native ambient action receipt")
        n=len(timeline)
        arm=buf[2+i*n:2+(i+1)*n]
        observations=[r for r in trace if r[0]=="observation"]
        need(len(arm)==len(observations)==n and len(buf)==2+2*n,"missing observations")
        for t,native,api in zip(timeline,observations,arm):
            need(len(native)==7 and len(api)==8 and native[:2]==["observation",t]
                 and api[:3]==["observation",label,t] and bits(native[2:])==bits(api[3:]),
                 "disagreement with thermal native readings")
        parsed.append(arm)
    reference,stimulus=parsed
    need(all(bits(a[3:])==bits(b[3:]) for a,b in zip(reference[:2],stimulus[:2])),
         "unmatched thermal reference prefix")
    # Independent qualitative boundary check: in these controlled examples,
    # warmer ambient gas reduces convective loss and cooler gas increases it.
    flux_delta=float(stimulus[3][-1])-float(reference[3][-1])
    need(flux_delta*float(delta)<0.0,"heat flow response has unexpected direction")
    need(bits(reference[-1][4:5])==bits(stimulus[-1][4:5])
         and bits(reference[-1][5:7])!=bits(stimulus[-1][5:7]),
         "ambient return was not distinct from body's continuing response")
    return {"profile":profile[0],"delta_degc":float(delta),"matched_native_api_rows":2*len(timeline),
            "signed_flux_delta_w":flux_delta,"sha256":hashlib.sha256(actual).hexdigest()}


def main():
    pulse,root,bio,rust=(str(Path(x).resolve(strict=True)) for x in sys.argv[1:])
    cases=[check(pulse,root,bio,rust,("female","43","1.68","65"),"3"),
           check(pulse,root,bio,rust,("male","39","1.76","72"),"-3")]
    print(json.dumps({"cases":cases,"matches_native":True,"http_equals_stdio":True,
                      "identical_pre_action":True,"ambient_return_verified":True,
                      "signed_flux_direction_checked":True,"clinical_validation":False,
                      "scope":"fictional-environment-thermoregulation-only"},sort_keys=True))


if __name__=="__main__":
    main()
