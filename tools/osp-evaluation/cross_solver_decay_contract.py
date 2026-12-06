"""Common, dimensionless coordinates for the intersection of two inert reference models."""
from dataclasses import dataclass
from decimal import Decimal
import re

SCHEMA = b"simumonde-cross-solver-inert-decay-v1"
INTENT = "shared-inert-coordinate-only-no-model-or-state-coupling"
MAX_INPUT = 256
COORDINATES_MS = tuple(range(0, 4001, 200))
DECIMAL = re.compile(rb"(?:0|[1-9][0-9]?)(?:\.[0-9]{1,6})?\Z")


def require(ok, message):
    if not ok:
        raise ValueError(message)


@dataclass(frozen=True)
class Case:
    label: str
    amount: bytes
    coefficient: bytes

    def osp_request(self):
        return (b'{"schema":"simumonde-osp-inert-ode-v1","initial_amount":'
                + self.amount + b',"decay_coefficient":' + self.coefficient + b'}\n')

    def road_request(self):
        header = (b"simumonde-inert-exchange-request-v1\ninitial-inert-amount\t"
                  + self.amount + b"\t0\nforward-rate-per-sec\t" + self.coefficient + b"\n")
        return header + b"".join(f"sample-ms\t{i}\n".encode("ascii") for i in COORDINATES_MS)


def parse(raw):
    require(type(raw) is bytes and 0 < len(raw) <= MAX_INPUT and raw.isascii() and raw.endswith(b"\n"),
            "invalid bounded numerical request")
    lines = raw[:-1].split(b"\n")
    require(len(lines) == 3 and lines[0] == SCHEMA, "unsupported shared equation")
    cases=[]
    for label, line in zip(("reference", "alternative"), lines[1:], strict=True):
        fields=line.split(b"\t")
        require(len(fields) == 3 and fields[0] == label.encode("ascii"), "unexpected case declaration")
        a,k=fields[1:]
        require(DECIMAL.fullmatch(a) and DECIMAL.fullmatch(k), "expected bounded plain decimal inputs")
        av,kv=Decimal(a.decode("ascii")),Decimal(k.decode("ascii"))
        require(Decimal(1) <= av <= Decimal(20) and Decimal("0.1") <= kv <= Decimal(2),
                "input falls outside both reference models")
        cases.append(Case(label,a,k))
    ref,alt=cases
    require(Decimal(ref.amount.decode("ascii")) == Decimal(alt.amount.decode("ascii"))
            and Decimal(ref.coefficient.decode("ascii")) != Decimal(alt.coefficient.decode("ascii")),
            "the pair varies the coefficient only")
    return cases
