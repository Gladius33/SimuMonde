#!/usr/bin/env python3
"""Exercise explicit fictional models across Rust and native Pulse."""
import json
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from struct import pack
import subprocess
import sys
import tempfile

probe, data, rust = [str(Path(p).resolve(strict=True)) for p in sys.argv[1:]]
model = "chronic-obstructive-pulmonary-disease"
ids = ("bronchitis", "left-emphysema", "right-emphysema")

def require(ok, message):
    if not ok: raise RuntimeError(message)

def run(args, work, check=True):
    return subprocess.run(args,cwd=work,capture_output=True,check=check,timeout=140)

def body(profile, values):
    lines=["simumonde-synthetic-respiratory-baseline-v1", "\t".join(("profile",*profile)), "duration-ms\t2000"]
    if values:
        lines += ["condition\t"+model] + ["\t".join(("parameter",k,v)) for k,v in reversed(tuple(zip(ids,values)))]
    return ("\n".join(lines)+"\n").encode("ascii")

def sig(raw, rust_path):
    lines = raw.decode("ascii").splitlines()
    head = lines[0].split("\t")
    if rust_path:
        require(head[:3]==["simumonde-api-respiratory-baseline-v1","pulse-4.4.0","5e29e5b"]
            and head[4:]==["2000","clinical-use-unsupported"],"unexpected adapter identity")
    else:
        require(head[:4]==["simumonde-native-respiratory-baseline-v1","pulse-4.4.0","4.4.0","5e29e5b"]
            and head[5]=="2000","unexpected direct native identity")
    table=[]
    for row in lines[1:]:
        label,*values=row.split("\t")
        require(len(values)==4,"unexpected result signal count")
        table.append((label,tuple(pack(">d",float(v)) for v in values)))
    require([row[0] for row in table]==["before","after"],"unordered outputs")
    return head[3 if rust_path else 4],table

with tempfile.TemporaryDirectory() as work, ThreadPoolExecutor(max_workers=4) as pool:
    directory=Path(work)
    fixtures=[
        (("male","39","1.76","72"),("0.27","0.19","0.31")),
        (("female","42","1.67","68"),("0.2","0.1","0.3")),
        (("male","39","1.76","72"),None),
    ]
    completed=[]
    for i,(profile, values) in enumerate(fixtures):
        file=directory/str(i); file.write_bytes(body(profile,values))
        native=[probe,"--respiratory-baseline",data,*profile,model if values else "plain","2000",*(values or ())]
        api=[rust,"respiratory-baseline",probe,data,file]
        completed.append((pool.submit(run,native,work),pool.submit(run,api,work)))
    parsed=[]
    for native,api in completed:
        left,right=sig(native.result().stdout,False),sig(api.result().stdout,True)
        require(left==right,"adapter differs from independent native process")
        parsed.append(right)
    require(any(a[1][1:]!=b[1][1:] for a,b in zip(parsed[0][1],parsed[2][1])),"no observed signal changed")
    for string,expect in [(model.encode(),b"UndeclaredModel"),(b"left-emphysema",b"InvalidParameter")]:
        bad=directory/"invalid"
        bad.write_bytes(body(*fixtures[0]).replace(string,b"unavailable"))
        out=run([rust,"respiratory-baseline",directory/"not-a-probe",data,bad],work,check=False)
        require(out.returncode!=0 and not out.stdout and expect in out.stderr,
                "invalid document was not rejected before provider configuration")
    info=run([rust,"respiratory-contract",probe,data],work).stdout
    require(b"tidal-volume-ml" in info and b"bronchitis,left-emphysema,right-emphysema" in info,"missing explicit contract")
print(json.dumps({"scope":"simumonde-pulse-respiratory-baseline-input-contract-v1",
      "tested_fictional_profiles":2,"native_matching_rows":6,"ordered_input_names_checked":True,
      "unknown_model_and_input_refused":True,"conditioned_vs_plain_observation_differs":True,
      "intervention_tested":False,"clinical_validation":False},sort_keys=True))
