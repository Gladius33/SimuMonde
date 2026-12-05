"""Cross-check a fixed anonymous OSP compartment model with two separate SciPy methods."""
import argparse
import json
import math
from pathlib import Path
import subprocess

from independent_transport_model import OBSERVER_IDS, STATE_IDS, SAMPLE_COUNT, load_model
from independent_transport_solver import METHODS, simulate
from private_osp_runtime import require
from transport_reference import canonical, collect_native, evaluate, sha

NATIVE_ENVELOPE = 1e-7
INDEPENDENT_ENVELOPE = 3e-9


def compare(reference, candidate, bound):
    """Align the same complete grid and evaluate each quantity in its own scale."""
    require(isinstance(bound,float) and 0 < bound <= NATIVE_ENVELOPE,"invalid numerical envelope")
    expected = {"dates","states","observers"}
    require(isinstance(reference,dict) and isinstance(candidate,dict)
            and expected <= set(reference) and expected <= set(candidate),
            "missing independent comparison series")
    dates,rdates=reference["dates"],candidate["dates"]
    def finite(value):
        return type(value) in (float,int) and -1e-8<=value<=1440 and math.isfinite(value)

    require(isinstance(dates,list) and isinstance(rdates,list) and len(dates)==len(rdates)==SAMPLE_COUNT
            and all(finite(a) and finite(b) and abs(a-b)<=2e-12 for a,b in zip(dates,rdates,strict=True))
            and all(a<b for a,b in zip(dates,dates[1:]))
            and all(a<b for a,b in zip(rdates,rdates[1:]))
            and dates[2]==rdates[2]==10.,"incompatible independent sampling grid")

    def get(group,key):
        row=group[key]
        require(isinstance(row,list) and len(row) in (1,SAMPLE_COUNT) and all(map(finite,row)),
                "invalid anonymous numeric series")
        return row if len(row)==SAMPLE_COUNT else row*SAMPLE_COUNT

    maximum = scaled = 0.
    count = 0
    for kind, ids in (("states",STATE_IDS),("observers",OBSERVER_IDS)):
        a,b=reference[kind],candidate[kind]
        require(isinstance(a,dict) and isinstance(b,dict) and set(a)==set(b)=={str(i) for i in ids},
                "incompatible anonymous series identities")
        for identifier in ids:
            key=str(identifier)
            for x,y in zip(get(a,key),get(b,key),strict=True):
                delta=abs(x-y)
                maximum=max(maximum,delta)
                scaled=max(scaled,delta/(1+abs(x)))
                count+=1
    require(scaled<=bound,"independent numerical agreement exceeded accepted envelope")
    return {"quantity_samples":count,"max_absolute_delta_model_units":maximum,
            "max_scaled_delta":scaled,"scaled_comparison_bound":bound}


def run(runtime,fixtures):
    # No mandatory dependency: import only for an explicitly selected reference run.
    import numpy
    import scipy
    from scipy.integrate import solve_ivp
    first=load_model(fixtures,"case-01")
    second=load_model(fixtures,"case-02")
    require(first==second,"the two immutable aliases do not represent the same equations")
    outputs=collect_native(runtime,fixtures)
    before,after=(outputs[key] for key in ("case-01","case-02"))
    native=evaluate(before)
    require(before==after and evaluate(after)==native,"native reference aliases differ")
    candidate=json.loads(before)
    comparators={}
    for method in METHODS:
        independent=simulate(first,solve_ivp,method)
        comparators[method]={"independent_trace_sha256":sha(canonical(independent)),
                             "evaluations":independent["evaluations"],
                             **compare(candidate,independent,NATIVE_ENVELOPE)}
        if method==METHODS[0]:
            other=independent
    agreement=compare(other,independent,INDEPENDENT_ENVELOPE)
    return {
        "schema":"simumonde-osp-independent-transport-comparison-v1",
        "scope":"anonymous-multicompartment-mathematics-only", "native_provider":"osp-simmodel-native",
        "native_case_count":2,"native_trace_sha256":native["native_trace_sha256"],
        "scipy_version":scipy.__version__,"numpy_version":numpy.__version__,
        "separate_event_boundary_verified":True,"methods":comparators,"independent_pair":agreement,
        "clinical_validation":False,"treatment_modeled":False,"vendor_assets_bundled":False,
    }


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runtime",type=Path,required=True)
    parser.add_argument("--fixtures",type=Path,required=True)
    args=parser.parse_args()
    try:
        result=run(args.runtime,args.fixtures)
        print(canonical(result).decode("ascii").strip())
    except (ImportError,OSError,ValueError,TypeError,ArithmeticError,subprocess.SubprocessError) as error:
        parser.exit(2,f"independent transport reference refused: {error}\n")


if __name__=="__main__":
    main()
