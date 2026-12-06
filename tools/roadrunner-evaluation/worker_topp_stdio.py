#!/usr/bin/env python3
"""Private worker for one externally supplied, SHA-256-pinned, fictional Topp subsystem."""
import hashlib
import math
from pathlib import Path
import re
import sys

MODEL_SHA256 = "e86507d1dc05cbc37d5145eaaafb0ac627ba6f71d69652b3c72a9d129e15851a"
LIMIT = 1024
MODEL_LIMIT = 128 * 1024
COLUMNS = ("columns\tbranch\tsource-model-day\tglucose-mg-per-dl\t"
           "insulin-uu-per-ml\tbeta-cell-mass-mg")


def require(ok):
    if not ok:
        raise ValueError("the bounded fictional reference contract was not met")


def parse(raw):
    require(0 < len(raw) <= LIMIT and raw.isascii() and raw.endswith(b"\n"))
    head, clock, initial, sensitivity, event, *sample = raw[:-1].decode("ascii").split("\n")
    require(head == "simumonde-topp-reference-v1" and clock == "clock\ttopp-source-model-day")
    key, *state = initial.split("\t")
    require(key == "synthetic-initial" and len(state) == 3)
    sid, value = sensitivity.split("\t")
    eid, boundary = event.split("\t")
    require(sid == "sensitivity-factor" and eid == "compare-after")
    numbers = [*state, value]
    require(all(re.fullmatch(r"(?:0|[1-9][0-9]{0,3})(?:\.[0-9]{1,6})?", x) for x in numbers))
    g, i, b, si = map(float, numbers)
    require(1 <= g <= 1000 and 0 <= i <= 100 and 1 <= b <= 1000 and 0.1 <= si <= 1)
    times = [entry.removeprefix("sample-model-day\t") for entry in sample]
    require(all(entry.startswith("sample-model-day\t") for entry in sample)
            and 3 <= len(times) <= 16
            and all(re.fullmatch(r"0|[1-9][0-9]{0,2}", x) for x in [boundary, *times]))
    cut = int(boundary)
    grid = list(map(int, times))
    require(grid[0] == 0 and grid[-1] <= 365 and cut in grid[1:-1]
            and all(a < b for a, b in zip(grid, grid[1:])))
    return (g, i, b), si, cut, grid


def execute(model, case):
    import roadrunner
    require(roadrunner.__version__ == "2.11.0")
    initial, si, cut, grid = case
    vm = ("[G]", "[I]", "[B]")
    rows = [f"simumonde-topp-reference-result-v1\tfictional-metabolic-subsystem-only\ttopp-source-model-day\t{cut}",
            COLUMNS]
    for arm in ("control", "production-factor", "response-factor"):
        solver = roadrunner.RoadRunner(model)
        solver.integrator.setValue("relative_tolerance", 1e-12)
        solver.integrator.setValue("absolute_tolerance", 1e-13)
        solver.integrator.setValue("maximum_num_steps", 100000)
        for key, value in zip(vm, initial, strict=True):
            solver[key] = value
        solver["si"] = si
        prior = 0
        for day in grid:
            if day > 0:
                if prior == cut and arm == "production-factor":
                    solver["R0"] = solver["R0"] * 0.7
                elif prior == cut and arm == "response-factor":
                    solver["si"] = solver["si"] * 1.6
                require(solver.oneStep(float(prior), float(day - prior)) == day and solver["time"] == day)
            values = [float(solver[key]) for key in vm]
            require(all(math.isfinite(x) and -1e-8 <= x <= 1e6 for x in values))
            rows.append("\t".join(["sample", arm, str(day), *(format(x, ".17g") for x in values)]))
            prior = day
    return "\n".join([*rows, f"complete\t{3 * len(grid)}", ""])


def main():
    try:
        require(len(sys.argv) == 2)
        case = parse(sys.stdin.buffer.read(LIMIT + 1))
        with Path(sys.argv[1]).open("rb") as source:
            raw = source.read(MODEL_LIMIT + 1)
        require(len(raw) <= MODEL_LIMIT and hashlib.sha256(raw).hexdigest() == MODEL_SHA256)
        output = execute(raw.decode("utf-8"), case)
    except (OSError, ImportError, ValueError, RuntimeError):
        print("metabolic reference worker refused", file=sys.stderr)
        return 2
    sys.stdout.write(output)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
