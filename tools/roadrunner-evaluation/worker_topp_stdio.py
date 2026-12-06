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
    require(head in ("simumonde-topp-reference-v1", "simumonde-topp-reference-v2")
            and clock == "clock\ttopp-source-model-day")
    factors = (0.7, 1.6)
    if head == "simumonde-topp-reference-v2":
        production, response, *sample = sample
        pp, pv = production.split("\t")
        rp, rv = response.split("\t")
        require((pp, rp) == ("production-ratio", "response-ratio")
                and all(re.fullmatch(r"(?:0|[1-9][0-9]{0,3})(?:\.[0-9]{1,6})?", x) for x in (pv, rv)))
        factors = tuple(map(float, (pv, rv)))
        require(0.6 <= factors[0] <= 1.2 and 0.7 <= factors[1] <= 1.8)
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
    return (g, i, b), si, cut, grid, factors


BRANCHES = ("control", "production-factor", "response-factor")
WORKER_SCHEMA = "simumonde-topp-observed-worker-v1"
RESUME = "simumonde-topp-observed-resume-v1"
SCOPE = "fictional-metabolic-subsystem-only"
CLOCK = "topp-source-model-day"


def parse_reconstruction(raw):
    require(len(raw) <= LIMIT + 512 and raw.isascii())
    lines = raw.split(b"\n", 4)
    require(len(lines) == 5)
    schema, scope, units, day, phase = lines[0].decode("ascii").split("\t")
    require((schema, scope, units) == (WORKER_SCHEMA, SCOPE, CLOCK)
            and re.fullmatch(r"[1-9][0-9]{0,2}", day))
    _, si, cut, grid, factors = parse(lines[-1])
    first = int(day)
    require(first in grid[1:-1] and phase ==
            ("parameter-change-not-applied" if first <= cut else "parameter-change-applied"))
    state = {}
    for branch, row in zip(BRANCHES, lines[1:4], strict=True):
        tag, name, *values = row.decode("ascii").split("\t")
        require(tag == "boundary" and name == branch and len(values) == 3)
        require(all(re.fullmatch(r"-?[0-9]\.[0-9]{16}e-?[0-9]{1,3}", v) for v in values))
        point = tuple(map(float, values))
        require(all(math.isfinite(x) and -1e-8 <= x <= 1e6 for x in point))
        state[branch] = point
    return state, si, cut, grid, factors, first, phase


def execute(model, case, reconstruction=None):
    import roadrunner
    require(roadrunner.__version__ == "2.11.0")
    vm = ("[G]", "[I]", "[B]")
    if reconstruction is None:
        initial, si, cut, grid, factors = case
        start = 0
        states = dict.fromkeys(BRANCHES, initial)
        rows = [f"simumonde-topp-reference-result-v1\t{SCOPE}\t{CLOCK}\t{cut}", COLUMNS]
        days = grid
    else:
        states, si, cut, grid, factors, start, phase = reconstruction
        rows = [f"{RESUME}\t{SCOPE}\t{CLOCK}\t{start}\t{phase}", COLUMNS]
        days = grid[grid.index(start) + 1:]
    for arm in BRANCHES:
        solver = roadrunner.RoadRunner(model)
        solver.integrator.setValue("relative_tolerance", 1e-12)
        solver.integrator.setValue("absolute_tolerance", 1e-13)
        solver.integrator.setValue("maximum_num_steps", 100000)

        def apply_change():
            if arm == "production-factor":
                solver["R0"] = solver["R0"] * factors[0]
            elif arm == "response-factor":
                solver["si"] = solver["si"] * factors[1]

        for key, value in zip(vm, states[arm], strict=True):
            solver[key] = value
        solver["si"] = si
        if start > cut:
            apply_change()
        if start > 0:
            solver.model.setTime(float(start))
            require(solver["time"] == start)
        prior = start
        for day in days:
            if day > 0:
                if prior == cut:
                    apply_change()
                require(solver.oneStep(float(prior), float(day - prior)) == day and solver["time"] == day)
            values = [float(solver[key]) for key in vm]
            require(all(math.isfinite(x) and -1e-8 <= x <= 1e6 for x in values))
            rows.append("\t".join(["sample", arm, str(day), *(format(x, ".17g") for x in values)]))
            prior = day
    return "\n".join([*rows, f"complete\t{3 * len(days)}", ""])


def main():
    try:
        require(len(sys.argv) == 2 or (len(sys.argv) == 3 and sys.argv[2] == "--reconstruct"))
        resume = len(sys.argv) == 3
        request = sys.stdin.buffer.read(LIMIT + (513 if resume else 1))
        case = None if resume else parse(request)
        reconstructed = parse_reconstruction(request) if resume else None
        with Path(sys.argv[1]).open("rb") as source:
            raw = source.read(MODEL_LIMIT + 1)
        require(len(raw) <= MODEL_LIMIT and hashlib.sha256(raw).hexdigest() == MODEL_SHA256)
        output = execute(raw.decode("utf-8"), case, reconstructed)
    except (OSError, ImportError, ValueError, RuntimeError):
        print("metabolic reference worker refused", file=sys.stderr)
        return 2
    sys.stdout.write(output)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
