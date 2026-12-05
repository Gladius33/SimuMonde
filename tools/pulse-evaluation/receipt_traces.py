"""Structural checks for bounded fictional paired-study receipts.

A valid shape is neither proof of origin nor a validated medical prediction.
The trusted-binary recomputation command is a separate check.
"""
import math
import re
import struct

from study_inputs import require

TIME = re.compile(rb"[0-9]{1,10}")
NUMBER = re.compile(rb"[+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][+-]?[0-9]+)?")


def time_value(raw):
    require(TIME.fullmatch(raw), "invalid observation time in study")
    return int(raw)


def numeric(raw):
    require(len(raw) <= 48 and NUMBER.fullmatch(raw), "invalid study signal")
    value = float(raw)
    require(math.isfinite(value), "nonfinite study signal")
    return value


def paired_trace(lines, request, arm, units, onset_key, extra_keys, *, missing=False, limit=60000, stride=100):
    """Match both complete output arms to the exact requested observation grid."""
    params = {}
    grid = []
    for row in request.splitlines()[3:]:
        fields = row.split(b"\t")
        if len(fields) == 3 and fields[0] == b"parameter":
            require(fields[1] not in params, "duplicate study parameter")
            params[fields[1]] = fields[2]
        elif len(fields) == 2 and fields[0] == b"sample-ms":
            grid.append(time_value(fields[1]))
        else:
            raise ValueError("unexpected fictional study field")
    require(set(params) == {onset_key, *extra_keys}, "incorrect study parameters")
    onset = time_value(params[onset_key])
    require(4 <= len(grid) <= 16 and grid[0] == 0 and grid == sorted(set(grid))
            and grid[-1] <= limit and all(t % stride == 0 for t in grid)
            and onset in grid[1:-1], "invalid paired observation grid")
    columns = b"columns\t" + b"\t".join(units) + (b"\tmissing=-" if missing else b"")
    require(lines[1] == columns and len(lines) == 2 + 2 * len(grid),
            "wrong study units or observation count")
    result = []
    for i, label in enumerate((b"reference", arm)):
        previous_clock = None
        values = []
        for want, row in zip(grid, lines[2 + i * len(grid):2 + (i + 1) * len(grid)]):
            fields = row.split(b"\t")
            require(len(fields) == 4 + len(units)
                    and fields[:3] == [b"observation", label, str(want).encode()],
                    "study observations do not match requested grid")
            clock = numeric(fields[3])
            require(clock >= 0 and (previous_clock is None or previous_clock < clock),
                    "native observation clock does not advance")
            previous_clock = clock
            signals = [None if missing and cell == b"-" else struct.pack(">d", numeric(cell))
                       for cell in fields[4:]]
            values.append((struct.pack(">d", clock), signals))
        result.append(values)
    prefix = grid.index(onset) + 1
    require(result[0][:prefix] == result[1][:prefix], "study does not have a matched reference before action")
    return params, grid, result


AMBIENT = b"simumonde-api-ambient-course-v1"
AMBIENT_UNITS = (b"ambient-temperature:degC", b"core-temperature:degC",
                 b"skin-temperature:degC", b"convective-heat-loss:W")


def ambient(lines, request):
    p, grid, _ = paired_trace(lines, request, b"ambient-stimulus", AMBIENT_UNITS,
                              b"onset-ms", (b"return-ms", b"ambient-delta-degc"))
    h = lines[0].split(b"\t")
    onset, finish = (time_value(p[k]) for k in (b"onset-ms", b"return-ms"))
    require(len(h) == 9 and time_value(h[3]) == onset and time_value(h[4]) == finish
            and onset < finish and finish in grid[1:-1]
            and 0 < abs(numeric(h[5])) <= 4 and numeric(h[5]) == numeric(p[b"ambient-delta-degc"])
            and h[6:] == [b"20", b"restored-ambient-only", b"clinical-use-unsupported"],
            "thermal result does not match the requested ambient window")


SHUNT = b"simumonde-api-shunt-course-v1"
SHUNT_UNITS = (b"oxygen-saturation:fraction", b"arterial-oxygen-partial-pressure:mmHg",
               b"venous-oxygen-partial-pressure:mmHg", b"arterial-carbon-dioxide-partial-pressure:mmHg",
               b"cardiac-output:L/min")


def shunt(lines, request):
    p, grid, _ = paired_trace(lines, request, b"shunt-event", SHUNT_UNITS,
                              b"onset-ms", (b"withdrawal-ms", b"model-coefficient"))
    h = lines[0].split(b"\t")
    onset, finish = (time_value(p[k]) for k in (b"onset-ms", b"withdrawal-ms"))
    require(len(h) == 9 and time_value(h[3]) == onset and time_value(h[4]) == finish
            and onset < finish and finish in grid[1:-1]
            and 0 < numeric(h[5]) <= 0.5 and numeric(h[5]) == numeric(p[b"model-coefficient"])
            and h[6:] == [b"20", b"model-coefficient-not-shunt-fraction", b"clinical-use-unsupported"],
            "gas-exchange result does not match the requested model window")


EXPOSURE = b"simumonde-api-inhaled-exposure-v1"
EXPOSURE_UNITS = (b"plasma-concentration:ug/L", b"mass-in-blood:ug", b"mass-in-tissue:ug")


def exposure(lines, request):
    p, _, values = paired_trace(lines, request, b"fixture", EXPOSURE_UNITS,
                                    b"fixture-ms", (), missing=True, limit=180000, stride=1000)
    h = lines[0].split(b"\t")
    require(len(h) == 9 and h[3] == b"Albuterol" and time_value(h[4]) == time_value(p[b"fixture-ms"])
            and h[5:] == [b"20", b"sample-before-fixture", b"no-dosing-input", b"clinical-use-unsupported"],
            "exposure result does not match the pinned teaching fixture")
    require(all(v is None or struct.unpack(">d", v)[0] >= 0
                for arm in values for _, signals in arm for v in signals),
            "negative fictional exposure reading")


VALIDATORS = {AMBIENT: ambient, SHUNT: shunt, EXPOSURE: exposure}
