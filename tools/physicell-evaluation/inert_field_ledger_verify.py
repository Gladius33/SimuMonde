"""Independently verify one-way, unitless numerical stock across a synthetic method boundary."""
from fractions import Fraction
import math
from pathlib import Path
import re
import sys

ROAD=Path(__file__).resolve().parents[1]/"roadrunner-evaluation"
sys.path.insert(0,str(ROAD))
from inert_exchange import parse as parse_road, verify_rows as verify_road  # noqa: E402

SCHEMA=b"simumonde-unitless-field-ledger-study-v1"
WIRE_IN=b"simumonde-inert-field-ledger-input-v1"
WIRE_OUT=b"simumonde-inert-field-ledger-native-v1\t1.14.2\tunitless-math-only"
END=b"complete\t9\t8\tend-credit-after-field-step-no-feedback"
SCALE=10**12
N=8
STEPS=9
LIMIT=4096
MAX_POINT=2e-13
MAX_TOTAL=5e-12
R=Fraction(1,32)
MILLI={b"125":b"0.125",b"250":b"0.25",b"500":b"0.5"}
FLOAT=re.compile(rb"(?:0|[1-9][0-9]?)(?:\.[0-9]{1,22})?(?:e[+-][0-9]{2})?\Z")


def require(ok,message):
    if not ok:
        raise ValueError(message)


def parse(raw):
    require(type(raw) is bytes and 0<len(raw)<=100 and raw.isascii() and raw.endswith(b"\n"),
            "invalid bounded mathematical ledger request")
    fields=raw[:-1].split(b"\n")
    require(len(fields)==2 and fields[0]==SCHEMA
            and fields[1].startswith(b"source-coefficient-milli\t"),"unsupported numerical request")
    milli=fields[1][len(b"source-coefficient-milli\t"):]
    require(milli in MILLI,"unsupported source coefficient")
    return milli


def road_request(raw):
    milli=parse(raw)
    head=b"simumonde-inert-exchange-request-v1\ninitial-inert-amount\t1\t0\nforward-rate-per-sec\t"
    return head+MILLI[milli]+b"\n"+b"".join(f"sample-ms\t{i*125}\n".encode("ascii") for i in range(STEPS))


def schedule(req,source):
    model=parse_road(road_request(req))
    verify_road(model,source)
    values=[round(row[2]*SCALE) for row in source]
    require(values[0]==0 and all(0<=x<=SCALE for x in values)
            and all(a<=b for a,b in zip(values,values[1:])),"source stock cannot supply a monotone end-credit ledger")
    return values


def native_request(values):
    return WIRE_IN+b"\n"+b"".join(f"transfer\t{i}\t{stock}\n".encode("ascii") for i,stock in enumerate(values))


def implicit(field):
    # Dense Gauss–Jordan over exact rationals, independent of the vendor's
    # specialized tridiagonal floating-point implementation.
    rows=[]
    for i,amount in enumerate(field):
        neighbors=[j for j in (i-1,i+1) if 0<=j<N]
        row=[Fraction(0)]*N
        row[i]=1+len(neighbors)*R
        for j in neighbors:
            row[j]=-R
        rows.append(row+[amount])
    for i in range(N):
        pivot=rows[i][i]
        rows[i]=[x/pivot for x in rows[i]]
        for j,row in enumerate(rows):
            if j!=i:
                multiplier=row[i]
                rows[j]=[x-multiplier*y for x,y in zip(row,rows[i],strict=True)]
    return [row[-1] for row in rows]


def reference(values,credit_at_end=True):
    field=[Fraction(0)]*N
    rows=[field.copy()]
    for a,b in zip(values,values[1:]):
        delta=Fraction(b-a,SCALE)
        if credit_at_end:
            field=implicit(field)
            field[0]+=delta
        else:
            field[0]+=delta
            field=implicit(field)
        rows.append(field.copy())
    return rows


def verify(req,source,native):
    expected=schedule(req,source)
    require(type(native) is bytes and 0<len(native)<=LIMIT and native.isascii() and native.endswith(b"\n"),
            "invalid native field ledger")
    lines=native[:-1].split(b"\n")
    require(len(lines)==STEPS+2 and lines[0]==WIRE_OUT and lines[-1]==END,
            "unsupported native mathematical scope")
    wanted=reference(expected)
    row_reports=[]
    max_point=max_field=max_combined=0.
    for i,(raw,stock,points,source_row) in enumerate(zip(lines[1:-1],expected,wanted,source,strict=True)):
        fields=raw.split(b"\t")
        require(len(fields)==3+N and fields[:3]==[b"sample",str(i).encode("ascii"),str(stock).encode("ascii")]
                and all(FLOAT.fullmatch(x) for x in fields[3:]),"missing or incompatible field points")
        data=list(map(float,fields[3:]))
        require(all(0<=x<=1 for x in data),"invalid unitless field amplitude")
        observed=math.fsum(data)
        source_remaining=source_row[1]
        discrepancy=abs(source_remaining+observed-1)
        max_point=max(max_point,max(abs(x-float(y)) for x,y in zip(data,points,strict=True)))
        max_field=max(max_field,abs(observed-stock/SCALE))
        max_combined=max(max_combined,discrepancy)
        row_reports.append({"boundary_index":i,"rounded_transfer_trillionths":stock,
                            "source_remaining":source_remaining,"field_total":observed})
    require(max_point<=MAX_POINT and max_field<=MAX_POINT and max_combined<=MAX_TOTAL,
            "one-way stock, causality or reflecting field recurrence did not verify")
    return {"scope":"unitless-cell-free-mathematics-only","boundaries_checked":STEPS,"field_values_checked":STEPS*N,
            "quantization":"cumulative-trillionths-of-initial-unit-stock","maximum_field_point_error":max_point,
            "maximum_field_balance_error":max_field,"maximum_combined_balance_error":max_combined,
            "feedback_modelled":False,"clinical_validation":False,"contains_cells":False,"rows":row_reports}
