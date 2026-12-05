#!/usr/bin/env python3
"""Check the local multi-condition comparison against four separate native runs."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import runpy
import struct
from tempfile import TemporaryDirectory

from study_inputs import REVISION, digest, require, snapshot_data

helper=runpy.run_path(str(Path(__file__).with_name("verify-fictional-factorial.py")))
stage,run=(helper[name] for name in ("stage","run"))
MANIFEST="108bf3b2db3c286db762c08da2dfdc163329fe632ff398a45332763bbe40ab52"
NATIVE="simumonde-native-cardio-renal-pulmonary-v1"
SCHEMA="simumonde-fictional-cardio-renal-pulmonary-v1"
FIELDS=(
    ("oxygen-saturation","fraction"),
    ("arterial-oxygen-partial-pressure","mmHg"),
    ("arterial-carbon-dioxide-partial-pressure","mmHg"),
    ("cardiac-output","L/min"),("pulmonary-ventilation","L/min"),
    ("mean-arterial-pressure","mmHg"),("renal-blood-flow","mL/min"),
    ("native-glomerular-net-path-flow","mL/min"),("native-averaged-ureter-path-flow","mL/min"),
)
NAMES=("reference","pulmonary-only","renal-only","combined")
CASES=(
    (("female","43","1.68","65"),("0.21","0.23","0.19"),("2000","23000","0.16"),
     ("0","2000","4500","15000","23000","27000","43000","76000")),
    (("male","39","1.76","72"),("0.12","0.1","0.14"),("4000","24000","0.1"),
     ("0","2000","4000","8000","16000","24000","32000","58000","100000")),
)


def bits(values):
    return struct.pack(f"!{len(values)}d",*map(float,values))


def read_native(raw,coeff,effort,grid):
    first,*items=raw.decode("ascii").splitlines()
    h=first.split("\t")
    require(len(h)==13 and h[:4]==[NATIVE,"pulse-4.4.0","4.4.0",REVISION[:7]]
            and bits(h[4:7])==bits(coeff) and tuple(h[7:9])==effort[:2]
            and bits(h[9:10])==bits(effort[2:]) and h[10:]==["20",str(len(grid)),"sample-before-exercise-command"],
            "native arm identity and received input mismatch")
    rows={}
    event={}
    for line in items[:-1]:
        fields=line.split("\t")
        kind,when=fields[:2]
        if kind=="observation":
            require(len(fields)==12 and when not in rows,"unknown native observation")
            rows[when]=tuple(map(float,fields[3:]))
        elif kind=="exercise":
            require(len(fields)==4 and fields[3]=="accepted-by-model" and when not in event,
                    "invalid native exercise receipt")
            event[when]=float(fields[2])
        else:
            raise ValueError("unexpected native result")
    require(tuple(rows)==grid and event=={effort[0]:float(effort[2]),effort[1]:0.}
            and items[-1]==f"complete\t{grid[-1]}\tsample-before-exercise-command",
            "wrong native grid or exercise controls")
    return rows


def compare(case,api,probe,data,root):
    profile,coeff,effort,grid=case
    lung,left,right=coeff
    masks=(("0","0","0"),(lung,"0","0"),("0",left,right),coeff)
    req=("\n".join((SCHEMA,"\t".join(("profile",*profile)),"\t".join(("initial-model",*coeff)),
                    "\t".join(("exercise-window",*effort)),*(f"sample-ms\t{i}" for i in grid),""))).encode()
    rust=run([api,"cardio-renal-pulmonary-run-stdin",probe,data],root,req)
    native=[]
    for arm in masks:
        raw=run([probe,"--cardio-renal-pulmonary",data,*profile,*arm,*effort,*grid],root,limit=16384)
        native.append(read_native(raw,arm,effort,grid))
    lines=rust.decode("ascii").splitlines()
    require(len(lines)==12+len(grid)*len(FIELDS)
            and lines[5]=="renal-output-scope\tnative-signed-path-and-average-diagnostics-not-observed-kidney-function"
            and lines[-1]==f"complete\t{len(grid)}\tno-patient-treatment-or-outcomes-inferred",
            "wrong Rust result scope")
    counts=[]
    for i,arm in enumerate(native):
        n1=sum(v[7]<0 for v in arm.values()); n2=sum(v[8]<0 for v in arm.values())
        require(lines[6+i]==f"negative-native-renal-samples\t{NAMES[i]}\t{n1}\t{n2}",
                "the signed renal diagnostic was hidden or mislabeled")
        counts.append([n1,n2])
    require(any(native[0][t][1] != native[1][t][1] for t in grid),"no pulmonary-arm signal difference in the fixture")
    require(any(native[0][t][6] != native[2][t][6] for t in grid),"no renal-arm signal difference in the fixture")
    for line,(t,(i,(name,unit))) in zip(lines[11:-1],((t,ch) for t in grid for ch in enumerate(FIELDS)),strict=True):
        tag,when,observed,u,*args=line.split("\t")
        require((tag,when,observed,u)==("observed",t,name,unit),"mismatching declared signal or units")
        a,b,c,d=(arm[t][i] for arm in native)
        require(bits(args)==bits((a,b,c,d,(d-b)-(c-a))),"Rust failed to match native values and arithmetic")
    return {"profile":profile[0],"observations":len(grid)*len(FIELDS)*4,"native_arms":4,
            "points":len(grid),"negative_signed_renal_samples":counts,"stdout_sha256":digest(rust)}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for name in ("api","probe","data"):
        parser.add_argument("--"+name,type=Path,required=True)
    for name in ("api","probe"):
        parser.add_argument("--"+name+"-sha256",required=True)
    args=parser.parse_args()
    with TemporaryDirectory(prefix="simumonde-multiorgan-native-") as work:
        root=Path(work)
        api=stage(args.api,root/"api",args.api_sha256)
        probe=stage(args.probe,root/"probe",args.probe_sha256)
        data=root/"assets"
        actual,_=snapshot_data(args.data,data)
        require(actual==MANIFEST,"unexpected native data manifest")
        with ThreadPoolExecutor(max_workers=2) as pool:
            cases=list(pool.map(lambda c: compare(c,api,probe,data,root),CASES))
    require(any(any(n>0 for n in pair) for case in cases for pair in case["negative_signed_renal_samples"]),
            "the two regression cases did not exercise the signed diagnostic")
    print(json.dumps({"scope":"fictional-matched-native-multi-condition-only","clinical_validation":False,
                      "treatment_inferred":False,"signed_renal_diagnostic_not_clinical":True,
                      "api_sha256":args.api_sha256,"probe_sha256":args.probe_sha256,"cases":cases},sort_keys=True))


if __name__=="__main__":
    main()
