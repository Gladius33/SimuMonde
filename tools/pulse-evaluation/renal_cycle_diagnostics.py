"""Aggregate signed model-path observations over definitely closed native cycles."""
from dataclasses import dataclass
import argparse
import json
import math
from pathlib import Path
import re

from study_inputs import REVISION, digest, read_regular, require

HEADER = b"simumonde-native-cardio-renal-cycle-audit-v1"
BOUNDARY = b"sample-before-exercise-command"
TRACE_LIMIT = 256 * 1024
STEP_MS = 20


def scalar(raw):
    value=float(raw)
    require(math.isfinite(value),"nonfinite native diagnostic")
    return value


def tick(raw):
    require(re.fullmatch(rb"(?:0|[1-9][0-9]{0,4})",raw),"invalid native tick")
    t=int(raw)
    require(t<=30000 and t%STEP_MS==0,"native tick outside dense-grid contract")
    return t


@dataclass(frozen=True)
class Trace:
    onset: int
    withdrawal: int
    effort: float
    coefficients: tuple
    edges: tuple
    signals: tuple


def parse(raw):
    return parse_layout(raw,HEADER,b"tick",2)


def parse_layout(raw,header,record,width):
    require(0<len(raw)<=TRACE_LIMIT and raw.isascii() and raw.endswith(b"\n") and b"\r" not in raw,
            "invalid bounded cycle trace")
    first,*items=raw[:-1].split(b"\n")
    h=first.split(b"\t")
    require(len(h)==13 and h[:4]==[header,b"pulse-4.4.0",b"4.4.0",REVISION[:7].encode()]
            and h[10]==b"20" and h[12]==BOUNDARY and h[11].isdigit() and len(h[11])<=4,
            "invalid dense native identity or grid")
    coefficients=tuple(map(scalar,h[4:7]))
    require(all(0<=v<=hi for v,hi in zip(coefficients,(.35,.6,.6),strict=True)),
            "invalid initial-model coefficients")
    onset,withdrawal=tick(h[7]),tick(h[8])
    effort=scalar(h[9])
    require(onset<withdrawal and onset>0 and onset%100==withdrawal%100==0 and 0<effort<=.3,
            "invalid diagnostic effort window")
    count=int(h[11])
    require(5<=count<=1501 and len(items)==count+3,"invalid dense observation count")
    source=iter(items)
    signals=[]; edges=[]; origin=None
    for i in range(count):
        fields=next(source,b"").split(b"\t")
        require(len(fields)==4+width and fields[0]==record,"invalid signed diagnostic row")
        at=tick(fields[1]); clock=scalar(fields[2]); mark=fields[3]
        require(at==i*STEP_MS and clock>=0 and mark in (b"0",b"1") and (i>0 or mark==b"0"),
                "unexpected observation time or event flag")
        if origin is None:
            origin=clock
        require(abs(clock-origin-at/1000.)<=1e-8,"native relative clock drift")
        if mark==b"1": edges.append(at)
        signals.append(tuple(map(scalar,fields[4:])))
        if at in (onset,withdrawal):
            cmd=next(source,b"").split(b"\t")
            require(len(cmd)==4 and cmd[0]==b"exercise" and tick(cmd[1])==at
                    and scalar(cmd[2])==(effort if at==onset else 0.)
                    and cmd[3]==b"accepted-by-model","invalid native action boundary")
    end=(count-1)*STEP_MS
    require(end>withdrawal and next(source,None)==b"\t".join((b"complete",str(end).encode(),BOUNDARY))
            and next(source,None) is None and len(edges)>=2,"missing terminal marker or closed native cycle")
    return Trace(onset,withdrawal,effort,coefficients,tuple(edges),tuple(signals))


def reduce(trace):
    cases=[]
    for start,end in zip(trace.edges[:-1],trace.edges[1:],strict=True):
        samples=trace.signals[start//STEP_MS:end//STEP_MS]
        require(samples and len(samples)*STEP_MS==end-start,"unclosed sampled native cycle")
        first,second=zip(*samples,strict=True)
        averaged=[math.fsum(series)/len(series) for series in (first,second)]
        integral=[a*(end-start)/60000 for a in averaged]
        phase=("before-exercise" if end<=trace.onset else
               "exercise" if trace.onset<=start and end<=trace.withdrawal else
               "after-exercise-withdrawal" if trace.withdrawal<=start else "crosses-command-boundary")
        cases.append({
            "start_ms":start,"end_ms":end,"phase":phase,"sample_count":len(samples),
            "signed_diagnostic_means_ml_min":averaged,"left_hold_integrals_ml":integral,
            "negative_ticks":[sum(v<0 for v in series) for series in (first,second)],
        })
    return {
        "scope":"signed-native-numerical-audit-only","quadrature":"left-hold-20-ms-excludes-terminal-tick",
        "signals":["native-glomerular-net-path-flow","native-averaged-ureter-path-flow"],
        "initial_model_coefficients":trace.coefficients,"effort_window":[trace.onset,trace.withdrawal,trace.effort],
        "excluded_initial_tail_ticks":trace.edges[0]//STEP_MS,
        "excluded_terminal_tail_ticks":len(trace.signals)-trace.edges[-1]//STEP_MS,
        "observed_closed_cycles":len(cases),
        "cycle_counts_with_negative_mean":[sum(c["signed_diagnostic_means_ml_min"][i]<0 for c in cases) for i in range(2)],
        "clinical_validation":False,"kidney_function_inferred":False,"native_state_distributed":False,
        "cycles":cases,
    }


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("trace",type=Path)
    args=parser.parse_args()
    try:
        body=read_regular(args.trace,TRACE_LIMIT)
        print(json.dumps(reduce(parse(body))|{"trace_sha256":digest(body)},sort_keys=True,allow_nan=False))
    except (OSError,ValueError,TypeError) as error:
        parser.exit(2,f"cycle diagnostic refused: {error}\n")


if __name__=="__main__":
    main()
