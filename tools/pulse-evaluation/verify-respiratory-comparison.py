#!/usr/bin/env python3
"""Compare two local fictional programs with separate true native executions."""
from concurrent.futures import ThreadPoolExecutor
from hashlib import sha256
import json
from pathlib import Path
import runpy
import struct
import subprocess
import sys
import tempfile

probe,data,bio,rust=[str(Path(s).resolve(strict=True)) for s in sys.argv[1:]]
serve=runpy.run_path(str(Path(__file__).with_name("verify-http-readiness.py")))["serve"]
model="chronic-obstructive-pulmonary-disease"
chosen=[("1000","0","0"),("2000","0","0.15"),("10000","0","0.3")]

def require(ok, message):
    if not ok: raise RuntimeError(message)

def doc(steps):
    return ("simumonde-synthetic-respiratory-comparison-v1\nprofile\tfemale\t42\t1.67\t68\n"
            f"condition\t{model}\nparameter\tbronchitis\t0.2\nparameter\tright-emphysema\t0.3\nparameter\tleft-emphysema\t0.1\n"
            + "".join("\t".join(("pair-step",*s))+"\n" for s in steps)).encode("ascii")

def run(args, work, source=None):
    return subprocess.run(args,cwd=work,input=source,capture_output=True,check=True,timeout=260).stdout

def bits(seq):
    return tuple(struct.pack(">d",float(v)) for v in seq)

with tempfile.TemporaryDirectory() as work, ThreadPoolExecutor(max_workers=3) as pool:
    direct=[probe,"--respiratory-controls",data,"female","42","1.67","68",model,"0.2","0.1","0.3"]
    a=pool.submit(run,direct+[f"{s[0]}:{s[1]}" for s in chosen],work)
    b=pool.submit(run,direct+[f"{s[0]}:{s[2]}" for s in chosen],work)
    stream=pool.submit(run,[rust,"request-stdin","run","pulse-4.4.0",probe,data],work,doc(chosen))
    with serve(rust,probe,data,bio,work,4,timeout=265) as send:
        status,pre=send("pulse-4.4.0/check",doc(chosen))
        require(status==200 and b"respiratory-comparison\tcontract-only\tnot-executed" in pre,"comparison contract not declared")
        status,bad=send("pulse-4.4.0/run",doc([(t,r,r) for t,r,_ in chosen]))
        require(status==400 and b"invalid-document" in bad,"no-op comparison was accepted")
        status,denied=send("biogears-8.2.0/run",doc(chosen))
        require(status==422 and b"unsupported-request" in denied,"false provider support")
        status,http=send("pulse-4.4.0/run",doc(chosen))
        require(status==200 and http==stream.result(),"HTTP did not match stdio")
    ref,alt=[p.result().decode("ascii").splitlines() for p in (a,b)]
    combined=http.decode("ascii").splitlines()
    head=combined[0].split("\t")
    require(head==["simumonde-api-respiratory-comparison-v1","pulse-4.4.0","5e29e5b",model,"3","1","10000","clinical-use-unsupported"],"unexpected declared and observed boundaries")
    require(bits(combined[1].split("\t")[1:])==bits(ref[1].split("\t")[1:])==bits(alt[1].split("\t")[1:]),"different baseline")
    require(len(combined)==len(ref)==len(alt)==5,"truncated or extra trace")
    for observed,native_a,native_b in zip(combined[2:],ref[2:],alt[2:]):
        p,r,s=[x.split("\t") for x in (observed,native_a,native_b)]
        require(len(p)==11 and p[:2]==["pair",r[1]] and r[1]==s[1] and bits(p[2:5])==bits((r[2],s[2],r[3]))
                and bits((s[3],))==bits((p[4],)) and bits(p[5:8])==bits(r[4:]) and bits(p[8:])==bits(s[4:]),
                "paired observations differ from separate native outputs")
print(json.dumps({"scope":"simumonde-native-respiratory-comparison-v1",
      "matching_independent_paired_rows":3,"common_control_rows":1,"first_observed_difference_ms":10000,
      "identical_control_arms_refused":True,"http_equals_stdio":True,
      "trace_sha256":sha256(http).hexdigest(),"clinical_validation":False,"intervention_tested":False},sort_keys=True))
