"""Private subprocess entry point; model and runtime staged by the parent only."""
from hashlib import sha256
import json
from pathlib import Path
import sys
import xml.etree.ElementTree as ET

from incretins_figure_alignment import FIGURE_BRANCH_PINS
from incretins_reference import BRANCH_PINS, PATHS, require, select
from simmodel_sealed_native import execute


def solve(runtime, model):
    with model.open("rb") as src:
        raw = src.read(18_000_001)
    require(0 < len(raw) <= 18_000_000 and sha256(raw).hexdigest() in (*BRANCH_PINS.values(), *FIGURE_BRANCH_PINS.values()))
    observed = select(ET.fromstring(raw))
    return execute(runtime,model,observed,{k:PATHS[k][1] for k in observed},461)


if __name__ == "__main__":
    try:
        runtime, model = tuple(map(Path,sys.argv[1:]))
        payload = json.dumps(solve(runtime,model),allow_nan=False).encode("ascii")
        require(len(payload)<=90_000)
        sys.stdout.buffer.write(payload+b"\n")
    except (ValueError,OSError,ET.ParseError):
        sys.stderr.write("incretins-reference-worker-refused\n")
        raise SystemExit(2)
