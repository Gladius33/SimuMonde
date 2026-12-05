"""Bounds for additional fictional native snapshot regression cases."""
from dataclasses import dataclass
import math
import re

from study_inputs import DECIMAL, require

SCHEMA=b"simumonde-fictional-oxygen-cycle-matrix-v1"
LIMIT=8192
MAX_CASES=6


@dataclass(frozen=True)
class Case:
    case_id: str
    native: tuple


def bounded_scalar(raw,lo,hi):
    require(len(raw)<=32 and DECIMAL.fullmatch(raw),"invalid fictional matrix scalar")
    value=float(raw)
    require(math.isfinite(value) and lo<=value<=hi,"fictional matrix scalar outside supported bounds")
    return format(value,".17g")


def offset(raw):
    require(re.fullmatch(rb"(?:0|[1-9][0-9]{0,4})",raw),"invalid fictional matrix time")
    t=int(raw)
    require(t<=60000 and t%100==0,"fictional matrix time outside bounded native grid")
    return t


def parse_matrix(raw):
    require(0<len(raw)<=LIMIT and raw.isascii() and raw.endswith(b"\n") and b"\r" not in raw,
            "invalid bounded fictional matrix")
    head,*records=raw[:-1].split(b"\n")
    require(head==SCHEMA and 2<=len(records)<=MAX_CASES,"invalid fictional matrix schema or case count")
    scenarios=[]
    unique_inputs=set()
    for index,line in enumerate(records,1):
        field=line.split(b"\t")
        require(13<=len(field)<=25 and field[0]==b"case" and field[1]==f"case-{index:02}".encode("ascii"),
                "unexpected fictional matrix case order or width")
        _,case_id,sex,age,height,weight,shape,onset,cut,*grid=field
        require(sex in (b"female",b"male"),"unsupported fictional sex model")
        params = tuple(bounded_scalar(v,*bounds) for v,bounds in zip((age,height,weight),
                                              ((18,65),(1.,2.5),(30,200)),strict=True))
        coefficient=bounded_scalar(shape,.01,.35)
        onset,cut=offset(onset),offset(cut)
        times=tuple(map(offset,grid))
        require(times[0]==0 and all(a<b for a,b in zip(times,times[1:]))
                and 0<onset<cut<times[-1] and onset in times and cut in times
                and sum(t>cut for t in times)>=2,"invalid sampled onset or checkpoint grid")
        native=((sex.decode("ascii"),*params),coefficient,onset,cut,times)
        require(native not in unique_inputs,"duplicate fictional native procedure")
        unique_inputs.add(native)
        scenarios.append(Case(case_id.decode("ascii"),native))
    require(len({case.native[0] for case in scenarios})>=2,"the matrix must exercise two distinct inputs")
    return tuple(scenarios)
