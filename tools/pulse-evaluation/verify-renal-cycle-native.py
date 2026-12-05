#!/usr/bin/env python3
"""Exercise the dense, signed diagnostic and its sparse cross-check on native Pulse."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import runpy
import struct
from tempfile import TemporaryDirectory

from renal_cycle_diagnostics import STEP_MS,TRACE_LIMIT,parse,reduce
from study_inputs import digest,require,snapshot_data

helper=runpy.run_path(str(Path(__file__).with_name("verify-fictional-factorial.py")))
stage,run=(helper[name] for name in ("stage","run"))
MANIFEST="108bf3b2db3c286db762c08da2dfdc163329fe632ff398a45332763bbe40ab52"
PROFILE=("female","43","1.68","65")
WINDOW=("2000","23000","0.16")
GRID=("0","2000","4500","15000","23000","27000","30000")
MODELS=(("reference",("0","0","0")),("combined",("0.21","0.23","0.19")))


def check(name,coeff,probe,root,data):
    args=(data,*PROFILE,*coeff,*WINDOW,*GRID)
    dense=run([probe,"--cardio-renal-cycle-audit",*args],root,limit=TRACE_LIMIT)
    sparse=run([probe,"--cardio-renal-pulmonary",*args],root,limit=16384)
    trace=parse(dense); result=reduce(trace)
    require(trace.coefficients==tuple(map(float,coeff))
            and (trace.onset,trace.withdrawal,trace.effort)==(int(WINDOW[0]),int(WINDOW[1]),float(WINDOW[2])),
            "dense input could not be tied to the requested arm")
    by_time={}
    for line in sparse.decode("ascii").splitlines():
        p=line.split("\t")
        if p[0]=="observation":
            require(len(p)==12 and p[1] not in by_time,"invalid sparse native result")
            by_time[p[1]]=p[-2:]
    require(tuple(by_time)==GRID,"mismatching sparse sampling grid")
    for t,pair in by_time.items():
        sampled=trace.signals[int(t)//STEP_MS]
        require(struct.pack("!2d",*sampled)==struct.pack("!2d",*map(float,pair)),
                "dense acquisition changed a native value")
    require(result["observed_closed_cycles"]>1,"not enough closed native cycles")
    return {"arm":name,"dense_ticks":len(trace.signals),"closed_cycles":result["observed_closed_cycles"],
            "sparse_points_matched":len(by_time),"negative_ticks":[sum(v[i]<0 for v in trace.signals) for i in range(2)],
            "negative_cycle_means":result["cycle_counts_with_negative_mean"],
            "trace_sha256":digest(dense),"sparse_sha256":digest(sparse)}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--probe",type=Path,required=True)
    parser.add_argument("--data",type=Path,required=True)
    parser.add_argument("--probe-sha256",required=True)
    args=parser.parse_args()
    with TemporaryDirectory(prefix="simumonde-renal-cycle-audit-") as work:
        root=Path(work)
        probe=stage(args.probe,root/"probe",args.probe_sha256)
        data=root/"assets"
        actual,_=snapshot_data(args.data,data)
        require(actual==MANIFEST,"unexpected native data manifest")
        with ThreadPoolExecutor(max_workers=2) as pool:
            jobs=[pool.submit(check,*model,probe,root,data) for model in MODELS]
            cases=[job.result() for job in jobs]
    require(cases[1]["negative_ticks"][0]>0,"the signed-filter diagnostic was not exercised")
    print(json.dumps({"scope":"numerical-native-path-diagnostics-not-observed-kidney-function",
                      "probe_sha256":args.probe_sha256,"clinical_validation":False,
                      "kidney_function_inferred":False,"cases":cases},sort_keys=True))


if __name__=="__main__":
    main()
