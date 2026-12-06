"""Portable mathematical check of the discrete reflecting scalar grid, not a tissue assay."""
from dataclasses import dataclass
from decimal import Decimal, localcontext
import math
import re

SCHEMA=b"simumonde-biofvm-scalar-diffusion-v1"
INTENT=b"cell-free-mathematical-reference-only"
HEADER=b"simumonde-biofvm-scalar-native-v1\t1.14.2\t"+INTENT
STEPS=(0,1,4,8)
N=8
BOUND=2e-13
PI=Decimal("3.141592653589793238462643383279502884197169399375105820974944592307816406286")
NUMBER=re.compile(rb"(?:0|[1-9][0-9]?)(?:\.[0-9]{1,22})?\Z")
MAX_WIRE=2048


def require(ok,message):
    if not ok:
        raise ValueError(message)


@dataclass(frozen=True)
class Case:
    mode: int
    milli: int


def parse(raw):
    require(type(raw) is bytes and 0<len(raw)<=100 and raw.isascii() and raw.endswith(b"\n"),
            "invalid closed numerical input")
    fields=raw[:-1].split(b"\n")
    require(len(fields)==3 and fields[0]==SCHEMA and fields[1] in (b"mode\t1",b"mode\t2")
            and fields[2] in (b"coefficient-milli\t125",b"coefficient-milli\t250",b"coefficient-milli\t500"),
            "unsupported mathematical mode or coefficient")
    return Case(int(fields[1].split(b"\t")[1]),int(fields[2].split(b"\t")[1]))


def decimal_cos(theta):
    # This fixed grid only needs bounded angles below 2 pi.
    total=part=Decimal(1)
    for k in range(1,72):
        part*=-(theta*theta)/Decimal((2*k)*(2*k-1))
        total+=part
    return total


def exact(case):
    with localcontext() as ctx:
        ctx.prec=70
        basis=[decimal_cos(PI*case.mode*(Decimal(i)+Decimal("0.5"))/N) for i in range(N)]
        eigenvalue=2*(1-decimal_cos(PI*case.mode/N))
        ratio=Decimal(case.milli)/Decimal(8000)  # D times fixed dt, grid spacing one
        return [[float(1+Decimal("0.25")*value/(1+ratio*eigenvalue)**step) for value in basis] for step in STEPS]


def verify(request, native):
    case=parse(request)
    require(type(native) is bytes and 0<len(native)<=MAX_WIRE and native.isascii() and native.endswith(b"\n"),
            "invalid native numerical wire")
    rows=native[:-1].split(b"\n")
    require(len(rows)==8 and rows[:3]==[HEADER,f"mode\t{case.mode}".encode("ascii"),
                                       f"coefficient-milli\t{case.milli}".encode("ascii")]
            and rows[-1]==b"complete\t4\t8\tnot-a-biological-model","native scope or inputs differ")
    want=exact(case)
    found=[]
    max_error=max_inventory=0.
    for i,(line,step) in enumerate(zip(rows[3:-1],STEPS,strict=True)):
        fields=line.split(b"\t")
        require(len(fields)==10 and fields[:2]==[b"row",str(step).encode("ascii")]
                and all(NUMBER.fullmatch(t) for t in fields[2:]),"invalid, unordered or incomplete native row")
        values=list(map(float,fields[2:]))
        require(all(0.75-BOUND<=x<=1.25+BOUND for x in values),"scalar is outside prescribed range")
        max_error=max(max_error,max(abs(a-b) for a,b in zip(values,want[i],strict=True)))
        max_inventory=max(max_inventory,abs(math.fsum(values)-N))
        found.append({"step":step,"values":values})
    old,new=(row["values"] for row in found[:2])
    residuals=[]
    ratio=case.milli/8000.
    for i,v in enumerate(new):
        laplacian=(new[max(0,i-1)]-v)+(new[min(N-1,i+1)]-v)
        residuals.append(abs((v-ratio*laplacian)-old[i]))
    max_residual=max(residuals)
    require(max(max_error,max_inventory,max_residual)<=BOUND,
            "native trace fails discrete eigenmode, inventory or boundary residual bound")
    return {"scope":INTENT.decode("ascii"),"mode":case.mode,"coefficient_milli":case.milli,
            "grid_cells":N,"compared_values":N*len(STEPS),"maximum_oracle_error":max_error,
            "maximum_total_inventory_error":max_inventory,"maximum_reflecting_residual":max_residual,
            "absolute_bound":BOUND,"clinical_validation":False,"contains_cells":False,"rows":found}
