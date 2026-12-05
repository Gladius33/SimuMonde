#!/usr/bin/env python3
"""Compare bounded authored synthetic controls with independent native runs."""
from concurrent.futures import ThreadPoolExecutor
from hashlib import sha256
import json
from pathlib import Path
import runpy
import struct
import subprocess
import sys
import tempfile

probe, data, bio, rust = [str(Path(p).resolve(strict=True)) for p in sys.argv[1:]]
serve = runpy.run_path(str(Path(__file__).with_name("verify-http-readiness.py")))["serve"]
model = "chronic-obstructive-pulmonary-disease"
chosen = [("1000","0"),("2000","0.15"),("10000","0.3")]
neutral = [(t,"0") for t,_ in chosen]
def demand(ok, reason):
    if not ok: raise RuntimeError(reason)

def document(steps):
    return ("simumonde-synthetic-respiratory-controls-v1\nprofile\tfemale\t42\t1.67\t68\n"
            f"condition\t{model}\nparameter\tbronchitis\t0.2\nparameter\tleft-emphysema\t0.1\nparameter\tright-emphysema\t0.3\n"
            +"".join(f"step\t{t}\t{v}\n" for t,v in steps)).encode("ascii")

def run(args, work, payload=None):
    item=subprocess.run(args,cwd=work,input=payload,capture_output=True,check=True,timeout=140)
    return item.stdout

def decode(raw,is_api):
    lines=raw.decode("ascii").splitlines()
    header=lines.pop(0).split("\t")
    if is_api:
        demand(header==["simumonde-api-respiratory-controls-v1","pulse-4.4.0","5e29e5b",model,"3","clinical-use-unsupported"],"wrong adapter response")
    else:
        demand(header[:6]==["simumonde-native-respiratory-controls-v1","pulse-4.4.0","4.4.0","5e29e5b",model,"3"],"wrong direct response")
    bits=lambda row:tuple(struct.pack(">d",float(v)) for v in row)
    name,*values=lines.pop(0).split("\t")
    demand(name=="baseline" and len(values)==4 and len(lines)==3,"wrong native trace shape")
    result=[]
    for row in lines:
        label,end,amount,*got=row.split("\t")
        demand(label=="step" and len(got)==4,"wrong accepted step")
        result.append((end,bits((amount,)),bits(got)))
    return bits(values),result

with tempfile.TemporaryDirectory() as work, ThreadPoolExecutor(max_workers=3) as pool:
    direct=[probe,"--respiratory-controls",data,"female","42","1.67","68",model,"0.2","0.1","0.3"]
    ref_control=pool.submit(run,direct+[f"{t}:{v}" for t,v in chosen],work)
    ref_neutral=pool.submit(run,direct+[f"{t}:{v}" for t,v in neutral],work)
    stream=pool.submit(run,[rust,"request-stdin","run","pulse-4.4.0",probe,data],work,document(chosen))
    with serve(rust,probe,data,bio,work,4,timeout=145) as send:
        check=send("pulse-4.4.0/check",document(chosen))
        demand(check[0]==200 and b"respiratory-controls\tcontract-only\tnot-executed" in check[1] and b"control\texercise\t" in check[1],"no declared control preflight")
        bad=send("pulse-4.4.0/run",document([("1000","0"),("999","0.1")]))
        demand(bad[0]==400 and b"invalid-document" in bad[1],"bad timeline was accepted")
        refused=send("biogears-8.2.0/run",document(chosen))
        demand(refused==(422,b"simumonde-request-error-v1\tunsupported-request\n"),"undeclared provider not refused")
        status,http=send("pulse-4.4.0/run",document(chosen))
        demand(status==200 and http==stream.result(),"stream and HTTP differ")
    base,controlled=decode(http,True)
    base2,ref=decode(ref_control.result(),False)
    base3,rest=decode(ref_neutral.result(),False)
    demand(base==base2==base3 and controlled==ref and controlled[0]==rest[0],"direct native trace or pre-change prefix differed")
    difference=sum(x[2][1:]!=y[2][1:] for x,y in zip(controlled[1:],rest[1:]))
print(json.dumps({"scope":"simumonde-native-respiratory-controls-local-v1",
      "matching_independent_control_rows":len(controlled),"post_control_rows_with_observed_difference":difference,
      "control_is_exercise_not_treatment":True,"common_baseline_and_first_row_exact":True,
      "http_equals_stdio":True,"invalid_timeline_and_unsupported_provider_refused":True,
      "selected_trace_sha256":sha256(http).hexdigest(),"clinical_validation":False},sort_keys=True))
