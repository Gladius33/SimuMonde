"""Bound numerical ensemble input, not a patient or treatment schema."""
from dataclasses import dataclass
import re

from fixture_runtime import require

SCHEMA="simumonde-fictional-tissue-assay-v1"
LIMIT=128
SEED_MAX=999_999_999
HORIZONS=(60,120,180)
WIRE=re.compile(rb"simumonde-fictional-tissue-assay-v1\nseed-left\t([1-9][0-9]{0,8})\nseed-right\t([1-9][0-9]{0,8})\nhorizon-min\t(60|120|180)\n")


@dataclass(frozen=True)
class Assay:
    left_seed: int
    right_seed: int
    horizon: int

    @property
    def dates(self):
        return tuple(range(0,self.horizon+1,60))

    def cases(self):
        return (("left",self.left_seed),("right",self.right_seed))


def parse(raw):
    require(isinstance(raw,bytes) and 0<len(raw)<=LIMIT and raw.isascii(),
            "invalid bounded fictional assay input")
    found=WIRE.fullmatch(raw)
    require(found is not None,"unknown fields in the fictional assay")
    a,b,end=map(int,found.groups())
    require(a!=b,"two different fictional seeds are required")
    return Assay(a,b,end)
