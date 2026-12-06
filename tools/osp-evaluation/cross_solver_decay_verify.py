"""Recheck both numerical results and only their common normalized coordinate."""
from decimal import Decimal, localcontext
import json
import math
from pathlib import Path
import sys

from cross_solver_decay_contract import COORDINATES_MS, require
from run_inert_decay import BOUND, compare as compare_osp

ROAD_ROOT = Path(__file__).resolve().parents[1] / "roadrunner-evaluation"
sys.path.insert(0,str(ROAD_ROOT))
from inert_exchange import parse as parse_road, verify_rows as verify_road  # noqa: E402


def canonical(obj):
    return (json.dumps(obj,sort_keys=True,separators=(",",":"),allow_nan=False)+"\n").encode("ascii")


def verify_case(case, osp, road):
    require(type(osp) is dict and set(osp)=={"times","values"} and type(road) is list,
            "only the fixed solver fields are comparable")
    model=parse_road(case.road_request())
    initial=model.amount_a
    native_grid,osp_error=compare_osp(canonical(osp),initial,model.rate_per_sec)
    road_report=verify_road(model,road)
    # OSP uses unspecified native coordinates. Only A/A0 at aligned numerical t is shared.
    tolerance=(BOUND+road_report["absolute_stock_error_limit"])/initial
    normalized=[]
    with localcontext() as ctx:
        ctx.prec=70
        k=Decimal(case.coefficient.decode("ascii"))
        for ms,t,amount,rr in zip(COORDINATES_MS,native_grid["times"],native_grid["values"],road,strict=True):
            tau=Decimal(ms)/Decimal(1000)
            require(abs(t-rr[0])<=1e-12 and math.isfinite(rr[1]), "solver grids disagree")
            a,b=amount/initial,rr[1]/initial
            reference=float((-k*tau).exp())
            require(max(abs(a-b),abs(a-reference),abs(b-reference)) <= tolerance,
                    "normalized common coordinate disagrees")
            normalized.append([ms,a,b,reference])
    return {"case":case.label,"model_time_is_dimensionless_here":True,
            "quantity":"remaining-fraction-of-initial-inert-stock",
            "compared_points":len(normalized),"normalized_absolute_error_bound":tolerance,
            "maximum_inter_solver_error":max(abs(a-b) for _,a,b,_ in normalized),
            "maximum_reference_errors":[max(abs(a-ref) for _,a,_,ref in normalized),
                                        max(abs(b-ref) for _,_,b,ref in normalized)],
            "osp_native_absolute_error":osp_error,
            "rows":[{"coordinate_milli":ms,"osp_fraction":a,"roadrunner_fraction":b,"analytic_fraction":ref}
                    for ms,a,b,ref in normalized],
            "receiver_mapping_established":False}


def contrasts(reference, alternative):
    ref,alt=reference["rows"],alternative["rows"]
    require(len(ref)==len(alt)==len(COORDINATES_MS),"missing paired coordinates")
    error_bound=reference["normalized_absolute_error_bound"]+alternative["normalized_absolute_error_bound"]
    result=[]
    for a,b in zip(ref,alt,strict=True):
        require(a["coordinate_milli"]==b["coordinate_milli"],"comparison grid differs")
        differences={field:b[field]-a[field] for field in ("osp_fraction","roadrunner_fraction","analytic_fraction")}
        require(abs(differences["osp_fraction"]-differences["roadrunner_fraction"]) <= error_bound,
                "paired normalized contrast disagrees")
        result.append({"coordinate_milli":a["coordinate_milli"],**differences})
    return {"quantity":"alternative-minus-reference-remaining-inert-fraction",
            "cross_solver_absolute_error_bound":error_bound,"rows":result}
