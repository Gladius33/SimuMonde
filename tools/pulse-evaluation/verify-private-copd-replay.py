#!/usr/bin/env python3
"""Private numerical regression of a fictional native respiratory course."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
import json
import math
import os
from pathlib import Path
import re
import struct
import tempfile

from study_inputs import MAX_BINARY, SHA_RE, collect_worker, digest, read_regular, require, snapshot_data


SCHEMA="simumonde-fictional-copd-checkpoint-matrix-v1"
LIMIT=8192
CAP=8*1024*1024
CHANNELS=("native-clock:s","heart-rate:per-min","respiratory-rate:per-min",
          "tidal-volume:mL","expiratory-resistance:cmH2O.s/L")
DECIMAL=re.compile(r"[0-9]{1,6}(?:\.[0-9]{1,12})?")
UINT=re.compile(r"0|[1-9][0-9]{0,8}")
IDENTITY=re.compile(r"[a-f0-9]{0,64}")
NATIVE_SCOPE="non-clinical-software-only"


def decimal(value,lo,hi):
    require(bool(DECIMAL.fullmatch(value)), "expected bounded decimal fixture input")
    number=float(value)
    require(lo<=number<=hi,"fixture number outside authored contract")
    return number


def uint(value,hi=60000):
    require(bool(UINT.fullmatch(value)) and int(value)<=hi,"invalid bounded integer")
    return int(value)


def at(value):
    m=uint(value)
    require(m%100==0,"fixture timestamps must align to the declared grid")
    return m


@dataclass(frozen=True)
class Case:
    id:str
    profile:tuple
    onset:int
    cut:int
    initial:tuple
    event:tuple
    grid:tuple
    binding:str

    def suffix(self):
        return tuple(t for t in self.grid if t>=self.cut)


def parse_matrix(raw):
    require(0<len(raw)<=LIMIT and raw.isascii() and raw.endswith(b"\n"),"invalid fixture matrix")
    header,*body=raw[:-1].decode("ascii").split("\n")
    require(header==SCHEMA and 2<=len(body)<=6,"expected two to six fictional cases")
    cases=[]
    for i,line in enumerate(body,1):
        p=line.split("\t")
        require(17<=len(p)<=30 and p[:2]==["case",f"case-{i:02}"],"invalid case row or identifier")
        require(p[2] in ("male","female"),"unknown model profile label")
        for raw_,lo,hi in zip(p[3:6],(18,1,30),(65,2.5,200),strict=True):
            decimal(raw_,lo,hi)
        onset,cut=map(at,p[6:8])
        initial=tuple(decimal(x,0,0.35) for x in p[8:11])
        event=tuple(decimal(x,0,0.6) for x in p[11:14])
        require(any(initial) and initial!=event and all(a<=b for a,b in zip(initial,event)),
                "expected distinct bounded model shapes")
        grid=tuple(map(at,p[14:]))
        require(grid==tuple(sorted(set(grid))) and grid[0]==0 and 0<onset<cut
                and onset in grid and cut in grid[:-1],"invalid model event or checkpoint grid")
        binding=digest((SCHEMA+"\n"+line+"\n").encode("ascii"))
        cases.append(Case(p[1],tuple(p[2:6]),onset,cut,tuple(p[8:11]),tuple(p[11:14]),grid,binding))
    return cases


def frame(raw,binding):
    head,lf,body=raw.partition(b"\n")
    require(lf and len(head)<=160 and head.isascii(),"invalid private capture frame")
    fields=head.decode("ascii").split("\t")
    require(len(fields)==4 and fields[:2]==["simumonde-native-copd-private-frame-v1",binding],
            "checkpoint frame not bound to the authored case")
    n,s=uint(fields[2],16384),uint(fields[3],CAP)
    require(n>0 and s>0 and len(body)==n+s,"checkpoint framing length mismatch")
    return body[:n],body[n:]


def native_lines(raw):
    require(raw and len(raw)<=16384 and raw.isascii() and raw.endswith(b"\n"),"invalid bounded native trace")
    return [r.split("\t") for r in raw[:-1].decode("ascii").split("\n")]


def numbers(row,origin,expected):
    require(len(row)==7 and at(row[1])==expected,"incorrect observed row and clock")
    values=tuple(map(float,row[2:]))
    require(all(math.isfinite(x) and x>=0 for x in values) and values[1]>0,
            "nonfinite or missing provider observation")
    require(abs(values[0]-origin)<=1e-8,"provider clock differs from requested grid")
    return values


def captured(raw,case,snapshot_bytes):
    lines=native_lines(raw)
    head=lines[0]
    require(len(head)==16 and head[:3]==["simumonde-native-copd-roundtrip-v1","pulse-4.4.0","4.4.0"]
            and IDENTITY.fullmatch(head[3]) and head[4:6]==["event",str(case.onset)]
            and uint(head[7],16)==len(case.grid) and head[-2:]==["sample-before-exacerbation",str(case.cut)],
            "unexpected capture trace identity or grid")
    require(tuple(map(float,head[8:14]))==tuple(map(float,case.initial+case.event)),"capture model shapes differ")
    step=uint(head[6],100)
    require(step and 100%step==0,"unsupported native time step")
    origin=float(lines[1][2])
    observed,same={},{}
    body=iter(lines[1:])
    for ms in case.grid:
        row=next(body)
        require(row[0]=="observation","missing continuous observation")
        observed[ms]=numbers(row,origin+ms/1000.,ms)
        if ms==case.cut:
            require(next(body)==["checkpoint",str(case.cut),str(snapshot_bytes)],
                    "wrong captured checkpoint byte count")
        if ms>=case.cut:
            row=next(body)
            require(row[0]=="restored","missing in-process restored observation")
            same[ms]=numbers(row,origin+ms/1000.,ms)
        if ms==case.onset:
            require(next(body)==["event",str(case.onset),"applied"],"wrong event boundary")
    require(list(body)==[["complete",str(case.grid[-1]),"sample-before-exacerbation"]],
            "extra or missing capture trace rows")
    return head[3],step,observed,same


def resumed(raw,case,native_revision,step,origin):
    lines=native_lines(raw)
    suffix=case.suffix()
    require(lines[0]==["simumonde-native-copd-private-resume-v1","pulse-4.4.0","4.4.0",
             native_revision,str(case.cut),str(step),str(len(suffix)),case.binding],
             "unexpected fresh-process identity or case token")
    require(len(lines)==len(suffix)+2 and lines[-1]==
            ["complete",str(suffix[-1]),"sample-before-exacerbation"],"unexpected fresh suffix rows")
    fresh={}
    for ms,row in zip(suffix,lines[1:-1],strict=True):
        require(row[0]=="fresh","expected fresh-process observation")
        fresh[ms]=numbers(row,origin+(ms-case.cut)/1000.,ms)
    return fresh


def gaps(a,b):
    require(b and tuple(b)==tuple(t for t in a if t>=next(iter(b))),"incomparable numerical grids")
    first={}
    maxima={}
    for i,name in enumerate(CHANNELS):
        first[name]=next((t for t in b if struct.pack("!d",a[t][i])!=struct.pack("!d",b[t][i])),None)
        maxima[name]=max(abs(a[t][i]-b[t][i]) for t in b)
    return {"samples":len(b),"first_difference_ms":first,"max_absolute_gap":maxima}


def native(binary,args,raw,root,cap):
    env={"LC_ALL":"C","HOME":str(root),"TMPDIR":str(root),"PATH":"/not-needed"}
    return collect_worker([binary,*args],cwd=root,input=raw,env=env,timeout=160,
                          output_limit=cap,private_checkpoint=True)


def check_worker(binary,data,case,root):
    with tempfile.TemporaryDirectory(dir=root) as work:
        args=["--copd-private-capture",data,*case.profile,"event",str(case.onset),
              *case.initial,*case.event,str(case.cut),*map(str,case.grid),case.binding]
        trace,snapshot=frame(native(binary,args,b"\n",work,CAP+32768),case.binding)
        revision,step,observed,same=captured(trace,case,len(snapshot))
        args=["--copd-private-resume",data,str(case.cut),str(step),str(observed[case.cut][0]),
              case.binding,*map(str,case.suffix())]
        header=f"simumonde-native-copd-private-resume-input-v1\t{case.binding}\t{len(snapshot)}\n".encode("ascii")
        fresh=resumed(native(binary,args,header+snapshot,work,32768),case,revision,step,observed[case.cut][0])
        return observed, {"same_process":gaps(observed,same),"fresh_process":gaps(observed,fresh),
                          "same_vs_fresh":gaps(same,fresh),"captured_transcript_sha256":digest(trace)}


def stage_probe(path,target,pin):
    require(bool(SHA_RE.fullmatch(pin)), "expected trusted local executable digest")
    raw=read_regular(path,MAX_BINARY)
    require(digest(raw)==pin,"native executable differs from the declared identity")
    with target.open("xb") as file:
        file.write(raw)
    target.chmod(0o500)
    return target


def check(matrix,stock,variant,pins,data,manifest_pin):
    require(pins[0]!=pins[1] and SHA_RE.fullmatch(manifest_pin),"distinct binary and data identities required")
    with tempfile.TemporaryDirectory(prefix="simumonde-private-copd-replay-") as work:
        root=Path(work)
        staged=[stage_probe(p,root/key,pin) for p,key,pin in zip((stock,variant),("stock","variant"),pins,strict=True)]
        frozen=root/"technical-assets"
        manifest,_=snapshot_data(data,frozen)
        require(manifest==manifest_pin,"technical asset manifest differs from the expected receipt")
        result=[]
        with ThreadPoolExecutor(max_workers=2) as pool:
            for case in matrix:
                a,b=(pool.submit(check_worker,probe,frozen,case,root) for probe in staged)
                stock_trace,stock_result=a.result()
                variant_trace,variant_result=b.result()
                result.append({"case":case.id,"binding":case.binding,"stock":stock_result,
                               "variant":variant_result,"uninterrupted_stock_vs_variant":gaps(stock_trace,variant_trace)})
    return {"scope":NATIVE_SCOPE,"binary_sha256":list(pins),"asset_manifest_sha256":manifest_pin,
            "cases":result,"native_checkpoint_exported":False,"configured_provider_replaced":False,
            "full_native_state_identity_attested":False,"clinical_validation":False}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for name in ("matrix","stock","variant","data"):
        parser.add_argument(name,type=Path)
    for name in ("matrix","stock","variant","data"):
        parser.add_argument(f"--{name}-sha256",required=True)
    args=parser.parse_args()
    try:
        raw=read_regular(args.matrix,LIMIT)
        require(bool(SHA_RE.fullmatch(args.matrix_sha256)) and digest(raw)==args.matrix_sha256,
                "fixture matrix differs from the expected digest")
        result=check(parse_matrix(raw),args.stock,args.variant,(args.stock_sha256,args.variant_sha256),
                     args.data,args.data_sha256)
    except (ValueError,OSError,IndexError,StopIteration,TypeError) as error:
        parser.exit(2,f"private retrospective checkpoint test refused: {error}\n")
    print(json.dumps({**result,"matrix_sha256":args.matrix_sha256},sort_keys=True,separators=(",",":")))


if __name__=="__main__":
    main()
