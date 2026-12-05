"""Numerical laterality audit for signed simulated renal paths, not a medical rate."""
import argparse
import json
import math
from pathlib import Path
import struct

from renal_cycle_diagnostics import STEP_MS,TRACE_LIMIT,parse_layout
from study_inputs import digest,read_regular,require

SCHEMA=b"simumonde-native-renal-path-decomposition-v1"


def parse(raw):
    return parse_layout(raw,SCHEMA,b"path-tick",3)


def bits(x):
    return struct.pack("!d",x)


def decompose(trace):
    cases=[]
    for start,end in zip(trace.edges[:-1],trace.edges[1:],strict=True):
        samples=trace.signals[start//STEP_MS:end//STEP_MS]
        require(samples and len(samples)*STEP_MS==end-start,"unclosed sampled native cycle")
        signed=[]; forward=[]; reverse=[]; opposing=0; cancelled=0
        for left,right,total in samples:
            require(bits(left+right)==bits(total),"native left/right sum is not the observed aggregate")
            positive=max(0.,left)+max(0.,right)
            negative=max(0.,-left)+max(0.,-right)
            signed.append(total)
            forward.append(positive)
            reverse.append(negative)
            opposing+=int((left<0<right) or (right<0<left))
            cancelled+=int(total<=0 and positive>0)
        duration=(end-start)/1000.
        require(duration>0,"invalid closed-cycle duration")
        volume=[math.fsum(path)*STEP_MS/1000 for path in (signed,forward,reverse)]
        cases.append({
            "start_ms":start,"end_ms":end,"samples":len(samples),
            "signed_native_integral_ml":volume[0],
            "forward_side_only_integral_ml":volume[1],
            "reverse_side_magnitude_integral_ml":volume[2],
            "opposing_direction_ticks":opposing,
            "nonpositive_sum_with_forward_side_ticks":cancelled,
        })
    # Check all observed totals as well as the subset used for integrals.
    require(all(bits(x+y)==bits(z) for x,y,z in trace.signals),
            "native sum mismatch in excluded edge fragment")
    return {"scope":"signed-native-path-decomposition-not-transport-or-kidney-function",
            "step_ms":STEP_MS,"sample_count":len(trace.signals),"closed_cycles":len(cases),
            "observed_sum_equals_native_pair_at_every_tick":True,
            "quadrature":"left-hold-closed-native-event-windows",
            "opposing_direction_ticks":sum(row["opposing_direction_ticks"] for row in cases),
            "nonpositive_sum_with_forward_side_ticks":sum(row["nonpositive_sum_with_forward_side_ticks"] for row in cases),
            "clinical_validation":False,"mass_transport_inferred":False,
            "cycles":cases}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("trace",type=Path)
    args=parser.parse_args()
    try:
        body=read_regular(args.trace,TRACE_LIMIT)
        print(json.dumps(decompose(parse(body))|{"trace_sha256":digest(body)},sort_keys=True,allow_nan=False))
    except (OSError,ValueError,TypeError) as error:
        parser.exit(2,f"renal path audit refused: {error}\n")


if __name__=="__main__":
    main()
