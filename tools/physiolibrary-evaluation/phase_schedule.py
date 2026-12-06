"""Fixed-prior schedule for the one published numerical fixture; not a general event detector."""
from decimal import Decimal
from fractions import Fraction
from project_trace import require

PHASE_FACTORS=(1,4,20,80,400)
GUARD_MICROSECONDS=2
PERIOD=Fraction(5,6)
AUDIT_SCHEMA="simumonde-windkessel-cs-phase-aware-observations-v1"


def validate_parameters(variables):
    by_name={}
    for v in variables:
        if v.name in ("pulses.HR","pulses.TD1"):
            require(v.name not in by_name,"ambiguous fixture phase parameter")
            by_name[v.name]=v
    for name,value,unit in (("pulses.HR","1.2","Hz"),("pulses.TD1","0.07","s")):
        v=by_name.get(name)
        require(v is not None and v.unit==unit and v.variability=="fixed" and v.causality=="parameter"
                and v.start is not None and Decimal(v.start)==Decimal(value),
                "incompatible fixed fixture timing parameters")


def timeline(factor):
    require(type(factor) is int and factor in PHASE_FACTORS,"unsupported bounded phase-aware base factor")
    points={Fraction(i,50*factor) for i in range(250*factor+1)}
    # Five known periodic reset boundaries before stop. The short deterministic
    # right guards disambiguate floating comparisons at a nominal boundary.
    for event in range(1,6):
        at=event*PERIOD
        points.update(at+Fraction(j*GUARD_MICROSECONDS,10**6) for j in range(7))
    return sorted(points)


def phase_grid(factor):
    points=timeline(factor)
    outputs={Fraction(i,50) for i in range(251)}
    for start,finish in zip(points,points[1:]):
        a,b=float(start),float(finish)
        require(a<b,"collapsed mathematical communication boundary")
        yield a,b-a,b if finish in outputs else None
