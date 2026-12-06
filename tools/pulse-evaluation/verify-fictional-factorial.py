#!/usr/bin/env python3
"""Independent native C++ comparison for the private Rust factorial scenario."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import math
import os
from pathlib import Path
import struct
import subprocess
from tempfile import TemporaryDirectory

from study_inputs import MAX_BINARY, REVISION, SHA_RE, digest, read_regular, require, snapshot_data

MANIFEST = "108bf3b2db3c286db762c08da2dfdc163329fe632ff398a45332763bbe40ab52"
FIELDS = ((0,"oxygen-saturation","fraction"), (1,"arterial-oxygen-partial-pressure","mmHg"),
          (3,"arterial-carbon-dioxide-partial-pressure","mmHg"), (4,"cardiac-output","L/min"),
          (5,"pulmonary-ventilation","L/min"), (6,"realized-work-rate","fraction-of-model-max"),
          (7,"metabolic-power","W"))
CASES = (
    (("female","43","1.68","65"), "0.3", 1000, "0.23", 4000,
     (0,1000,2500,4000,5000,10000,30000,60000,90000)),
    (("male","39","1.76","72"), "0.18", 2000, "0.18", 8500,
     (0,1000,2000,4500,8500,10500,20000,45000,70000,90000)),
)


RECOVERY_CASES=(
    (("female","36","1.66","61"),"0.21",4000,"0.16",1000,
     (0,1000,2500,4000,7000,15000,23000,30000,45000,70000,90000),23000),
    (("male","45","1.79","77"),"0.28",2000,"0.25",8500,
     (0,1000,2000,5000,8500,11000,28000,34000,48000,65000,95000),28000),
)

SHUNT_CASES = (
    (("female","43","1.68","65"), "0.19", 2000, "0.29", 18000,
     (0,2000,12000,18000,30000,50000,65000,90000),50000),
    (("male","39","1.76","72"), "0.24", 10000, "0.27", 3000,
     (0,3000,6000,10000,28000,52000,68000,92000),52000),
)


def controls(case, *, shunt=False):
    profile, initial, at, level, support, grid, *optional = case
    stop = optional[0] if optional else None
    primary_name = "shunt-model-coefficient" if shunt else "exercise-level"
    primary = (str(at), primary_name, level)
    fixed = (str(support), "fixed-virtual-support", "-")
    primary_commands = (primary,) if stop is None else (primary,(str(stop),primary_name,"0"))
    combined = tuple(sorted((*primary_commands,fixed),key=lambda c:int(c[0])))
    schema = "simumonde-fictional-native-shunt-factorial-v1" if shunt else "simumonde-fictional-native-factorial-v1"
    request = ("\n".join((schema,"profile\t"+"\t".join(profile),
                          "initial-fibrosis\t"+initial,*("command\t"+"\t".join(x) for x in combined),
                          *(f"sample-ms\t{i}" for i in grid),""))).encode()
    return request, primary_commands, (fixed,), combined


def stage(asset, to, digest_expected):
    require(SHA_RE.fullmatch(digest_expected), "expected independent binary identity")
    body=read_regular(asset,MAX_BINARY)
    require(digest(body)==digest_expected,"unexpected binary identity")
    with to.open("xb") as file:
        file.write(body)
    to.chmod(0o500)
    return to


def run(cmd,root,request=None,limit=131072):
    result=subprocess.run(cmd,cwd=root,
                          env={"PATH":os.defpath,"LC_ALL":"C","HOME":str(root),"TMPDIR":str(root)},
                          input=request,capture_output=True,timeout=420,check=True)
    require(not result.stderr and 0<len(result.stdout)<=limit and result.stdout.isascii()
            and result.stdout.endswith(b"\n"),"unexpected program reply")
    return result.stdout


def bits(values):
    return struct.pack(f"!{len(values)}d",*values)


def checked_rows(raw):
    out={}
    for line in raw.decode("ascii").splitlines():
        p=line.split("\t")
        if p[0]!="observation":
            continue
        data=tuple(map(float,p[2:]))
        t=int(p[1])
        require(len(data)==11 and all(map(math.isfinite,data)) and t not in out,"invalid native observation")
        out[t]=data
    return out


def evaluate(case,api,probe,data,root,*,shunt=False):
    profile,initial,at,level,support,grid,*optional=case
    stop=optional[0] if optional else None
    request,primary_commands,support_only,combined=controls(case,shunt=shunt)
    rust=run([api,"fictional-factorial-run-stdin",probe,data],root,request)
    arms=[]
    for label,program in (("reference",combined),("commanded",primary_commands),
                          ("commanded",support_only),("commanded",combined)):
        raw=run([probe,"--fictional-native-timeline",data,*profile,initial,label,str(len(program)),
                 *(v for each in program for v in each),*map(str,grid)],root,limit=16384)
        require(raw.splitlines()[0].split(b"\t")[:4]==[b"simumonde-native-fictional-timeline-v1",
                 b"pulse-4.4.0",b"4.4.0",REVISION[:7].encode()],"unexpected native reference")
        rows=checked_rows(raw)
        require(tuple(rows)==grid,"native grid mismatch")
        arms.append(rows)
    maxima={f:0. for _,f,_ in FIELDS}
    lines=rust.decode("ascii").splitlines()
    extra=int(stop is not None)
    factor = "shunt" if shunt else "exercise"
    if shunt:
        require(lines[0].startswith("simumonde-shunt-factorial-result-v1\t"),"wrong shunt result schema")
    if stop is not None:
        require(lines[2]==f"{factor}-withdrawal\t{stop}\tsupport-command-not-withdrawn","wrong withdrawal scope")
    require(len(lines)==6+extra+len(grid)*len(FIELDS) and lines[3+extra]=="attribution\tmatched-model-contrast-not-clinical-effect"
            and lines[-1]==f"complete\t{len(grid)}\tno-patient-treatment-or-outcomes-inferred","unexpected Rust output scope")
    matched_native = primary_changed = support_changed = 0
    for line,(t,(index,name,unit)) in zip(lines[5+extra:-1],((t,ch) for t in grid for ch in FIELDS),strict=True):
        kind,when,tag,u,*numbers=line.split("\t")
        require((kind,when,tag,u)==("observed",str(t),name,unit),"wrong published grid, signal or unit")
        values=tuple(source[t][index+1] for source in arms)
        a,b,c,d=values
        expected=(*values,b-a,d-c,c-a,d-b,(d-b)-(c-a))
        require(bits(tuple(map(float,numbers)))==bits(expected),"Rust reported different native values or contrast")
        maxima[name]=max(maxima[name],abs(expected[-1]))
        matched_native += 4
        primary_changed += int(t>at and a!=b)
        support_changed += int(t>support and b!=d)
    require(any(x>0 for x in maxima.values()),"no observed interaction in this regression")
    report={"profile":profile[0],"rows":len(grid),"channels":len(FIELDS),
            "native_arms":4,"stdout_sha256":digest(rust),"max_abs_interaction_by_channel":maxima}
    if shunt:
        require(primary_changed>0 and support_changed>0,"no distinguishable native model perturbations")
        report.update(shunt_ms=at, virtual_support_ms=support, shunt_withdrawal_ms=stop,
                      matched_native_values=matched_native, shunt_only_changed=primary_changed,
                      virtual_support_with_shunt_changed=support_changed, no_disease_prognosis=True)
    elif stop is not None:
        report.update(exercise_ms=at,virtual_support_ms=support,exercise_withdrawal_ms=stop,
                      withdrawal_does_not_issue_support_withdrawal=True)
    return report


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for name in ("api","probe","data"):
        parser.add_argument("--"+name,type=Path,required=True)
    for name in ("api","probe"):
        parser.add_argument("--"+name+"-sha256",required=True)
    cases = parser.add_mutually_exclusive_group()
    cases.add_argument("--recovery",action="store_true",help="verify the separately authored exercise withdrawal cases")
    cases.add_argument("--shunt",action="store_true",help="verify two separately authored fictional pulmonary model cases")
    args=parser.parse_args()
    with TemporaryDirectory(prefix="simumonde-factorial-native-") as work:
        root=Path(work)
        api=stage(args.api,root/"api",args.api_sha256)
        probe=stage(args.probe,root/"probe",args.probe_sha256)
        data=root/"assets"
        actual,_=snapshot_data(args.data,data)
        require(actual==MANIFEST,"unexpected native data manifest")
        with ThreadPoolExecutor(max_workers=2) as pool:
            cases=list(pool.map(lambda case: evaluate(case,api,probe,data,root,shunt=args.shunt),
                                SHUNT_CASES if args.shunt else RECOVERY_CASES if args.recovery else CASES))
    print(json.dumps({"scope":"fictional-matched-native-model-contrasts-only","clinical_validation":False,
                      "treatment_inferred":False,"shared_native_engine":True,
                      "primary_factor":"shunt" if args.shunt else "exercise",
                      "api_sha256":args.api_sha256,"probe_sha256":args.probe_sha256,"cases":cases},sort_keys=True))


if __name__=="__main__":
    main()
