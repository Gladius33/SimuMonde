#!/usr/bin/env python3
"""Compare side-specific signed paths to the native published combined signal."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import runpy
from tempfile import TemporaryDirectory

from renal_cycle_diagnostics import TRACE_LIMIT,parse as parse_cycles
from renal_path_decomposition import decompose,parse
from study_inputs import digest,require,snapshot_data

helper=runpy.run_path(str(Path(__file__).with_name("verify-renal-cycle-native.py")))
stage,run=(helper[name] for name in ("stage","run"))
MANIFEST="108bf3b2db3c286db762c08da2dfdc163329fe632ff398a45332763bbe40ab52"
PROFILE=("female","43","1.68","65")
WINDOW=("2000","23000","0.16")
GRID=("0","2000","4500","15000","23000","27000","30000")
MODELS=(("combined",("0.21","0.23","0.19")),("asymmetric-renal-only",("0","0.31","0.05")))
# One double conversion observed in native code; this is a software check.
UNIT_BOUND=1e-12


def check(name,coeff,probe,root,data):
    args=(data,*PROFILE,*coeff,*WINDOW,*GRID)
    raw=run([probe,"--renal-path-decomposition",*args],root,limit=TRACE_LIMIT)
    ref=run([probe,"--cardio-renal-cycle-audit",*args],root,limit=TRACE_LIMIT)
    paths,combined=parse(raw),parse_cycles(ref)
    require(paths.coefficients==combined.coefficients==tuple(map(float,coeff))
            and paths.effort==combined.effort==float(WINDOW[2])
            and paths.onset==combined.onset==int(WINDOW[0])
            and paths.withdrawal==combined.withdrawal==int(WINDOW[1])
            and paths.edges==combined.edges,"two runs differ in setup or native event grid")
    errors=[abs(a[2]*60-b[0]) for a,b in zip(paths.signals,combined.signals,strict=True)]
    maximum=max(errors)
    require(maximum<=UNIT_BOUND,"combined native rate does not match the side-resolved unit conversion")
    m=decompose(paths)
    return {"arm":name,"ticks":len(paths.signals),"closed_cycles":m["closed_cycles"],
            "opposing_direction_ticks":m["opposing_direction_ticks"],
            "nonpositive_sum_with_forward_side_ticks":m["nonpositive_sum_with_forward_side_ticks"],
            "max_native_unit_error_ml_min":maximum,"path_sha256":digest(raw),"combined_sha256":digest(ref)}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--probe",type=Path,required=True)
    parser.add_argument("--data",type=Path,required=True)
    parser.add_argument("--probe-sha256",required=True)
    args=parser.parse_args()
    with TemporaryDirectory(prefix="simumonde-renal-path-audit-") as work:
        root=Path(work)
        probe=stage(args.probe,root/"probe",args.probe_sha256)
        data=root/"assets"
        actual,_=snapshot_data(args.data,data)
        require(actual==MANIFEST,"unexpected native data manifest")
        with ThreadPoolExecutor(max_workers=2) as pool:
            jobs=[pool.submit(check,*model,probe,root,data) for model in MODELS]
            cases=[job.result() for job in jobs]
    require(any(c["opposing_direction_ticks"]>0 for c in cases),"path-direction test did not exercise opposing directions")
    print(json.dumps({"scope":"numerical-native-path-decomposition-not-transport-or-kidney-function",
                      "probe_sha256":args.probe_sha256,"clinical_validation":False,
                      "kidney_function_inferred":False,"mass_transport_inferred":False,
                      "cases":cases},sort_keys=True))


if __name__=="__main__":
    main()
