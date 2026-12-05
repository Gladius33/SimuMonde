"""One private native solver, two independent mathematical runs, no treatment effects."""
import argparse
import json
import math
from pathlib import Path
import subprocess

from private_osp_runtime import require
from run_inert_decay import BOUND, parse_request, read_request, run


def compare(runtime,fixture,reference,alternative,runner=run):
    reference_args=parse_request(reference)
    alternative_args=parse_request(alternative)
    require(reference_args!=alternative_args,"the two fictional inputs must differ")
    base=runner(runtime,fixture,reference)
    variant=runner(runtime,fixture,alternative)
    require(base["times"]==variant["times"],"unaligned native experiment times")
    delta=[a-b for b,a in zip(base["values"],variant["values"],strict=True)]
    residual=max(abs(value-(alternative_args[0]*math.exp(-alternative_args[1]*t)
                           -reference_args[0]*math.exp(-reference_args[1]*t)))
                 for t,value in zip(base["times"],delta,strict=True))
    require(residual<=2*BOUND,"paired mathematical trace failed its independent comparison bound")
    return {"schema":"simumonde-osp-inert-ode-comparison-v1",
            "scope":"two-independent-synthetic-ode-trajectories",
            "reference":base,"alternative":variant,"alternative_minus_reference":delta,
            "max_absolute_delta_error":residual,"native_model_coupling":False,
            "clinical_validation":False,"treatment_modeled":False}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for name in ("runtime","upstream-fixture","reference","alternative"):
        parser.add_argument("--"+name,type=Path,required=True)
    args=parser.parse_args()
    try:
        report=compare(args.runtime,args.upstream_fixture,read_request(args.reference),read_request(args.alternative))
        print(json.dumps(report,sort_keys=True,allow_nan=False))
    except (OSError,ValueError,TypeError,subprocess.SubprocessError) as error:
        parser.exit(2,f"OSP experiment refused: {error}\n")


if __name__=="__main__":
    main()
