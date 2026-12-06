"""Structural checks for bounded fictional paired-study receipts.

A valid shape is neither proof of origin nor a validated medical prediction.
The trusted-binary recomputation command is a separate check.
"""
import math
import re
import struct

from study_inputs import (CARDIO_FIELDS, CARDIO_PRESET_RESULT, CARDIO_RESULT, COPD_WINDOW_RESULT, FACTORIAL_RESULT,
                          SHUNT_FACTORIAL_RESULT, TIMELINE_RESULT, cardio_request, copd_window_request,
                          factorial_request, require, study_result_schema, timeline_request)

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


def exact_float(value):
    return struct.pack(">d", value)


def neutral_timeline(request, keys, horizon=60000):
    params, grid, sampling = {}, [], False
    for row in request.splitlines()[3:]:
        f = row.split(b"\t")
        if not sampling and len(f) == 3 and f[0] == b"parameter" and f[1] not in params:
            params[f[1]] = f[2]
        elif len(f) == 2 and f[0] == b"sample-ms":
            grid.append(time_value(f[1]))
            sampling = True
        else:
            raise ValueError("unexpected fictional study field")
    require(set(params) == set(keys) and 4 <= len(grid) <= 16 and grid[0] == 0
            and grid == sorted(set(grid)) and grid[-1] <= horizon
            and all(t % 100 == 0 for t in grid), "invalid parameter set or requested timeline")
    return params, grid


PROCESS_RESTORE = b"simumonde-api-fibrosis-process-restore-v1"
RESTORE_CHANNELS = (
    (b"native-clock", b"s"),
    (b"oxygen-saturation", b"fraction"),
    (b"arterial-oxygen-partial-pressure", b"mmHg"),
    (b"venous-oxygen-partial-pressure", b"mmHg"),
    (b"arterial-carbon-dioxide-partial-pressure", b"mmHg"),
    (b"cardiac-output", b"L/min"),
    (b"pulmonary-ventilation", b"L/min"),
)


def process_restore(lines, request):
    p, grid = neutral_timeline(request, (b"initial-fibrosis", b"support-ms", b"checkpoint-ms"))
    start, cut = (time_value(p[k]) for k in (b"support-ms", b"checkpoint-ms"))
    require(0 < start < cut and start in grid[1:-1] and cut in grid[1:-1],
            "checkpoint and support must be distinct requested boundaries")
    header = lines[0].split(b"\t")
    require(len(header) == 8 and 0 < numeric(p[b"initial-fibrosis"]) <= .35
            and exact_float(numeric(header[3])) == exact_float(numeric(p[b"initial-fibrosis"]))
            and header[4:] == [str(start).encode(), str(cut).encode(), b"20", b"clinical-use-unsupported"],
            "process audit header does not match request")
    receipt = lines[1].split(b"\t")
    require(len(receipt) == 4 and receipt[:2] == [b"checkpoint", str(cut).encode()]
            and 0 < time_value(receipt[2]) <= 8388608 and receipt[3] == b"private-native-process-pipe"
            and lines[2] == b"comparison\tcontinuous-versus-restored\tno-tolerance-or-equivalence-assumed",
            "wrong process boundary or unsupported replay claim")
    suffix = grid[grid.index(cut):]
    n = len(RESTORE_CHANNELS)
    require(len(lines) == 3 + n + 2 * len(suffix), "wrong process audit sample count")
    pairs = []
    first_clock = None
    for idx, offset in enumerate(suffix):
        pair = []
        for j, arm in enumerate((b"continuous", b"restored")):
            row = lines[3 + n + idx*2 + j].split(b"\t")
            require(row[:3] == [b"observation", arm, str(offset).encode()] and len(row) == n + 3,
                    "invalid process audit observation")
            signals = [numeric(v) for v in row[3:]]
            require(all(v >= 0 for v in signals) and signals[1] <= 1 and signals[2] > 0,
                    "invalid process audit signals")
            if first_clock is None:
                first_clock = signals[0]
            require(abs((signals[0] - first_clock) - (offset - cut)/1000) <= 2e-8,
                    "native clock and expected suffix do not align")
            pair.append(signals)
        pairs.append(pair)
    for i, (name, unit) in enumerate(RESTORE_CHANNELS):
        row = lines[3 + i].split(b"\t")
        changes = [(offset, abs(a[i]-b[i])) for offset, (a,b) in zip(suffix, pairs)
                   if exact_float(a[i]) != exact_float(b[i])]
        first = str(changes[0][0]).encode() if changes else b"-"
        peak = max((value for _, value in changes), default=0.0)
        require(len(row) == 5 and row[:3] == [b"difference", name, unit]
                and exact_float(numeric(row[3])) == exact_float(peak) and row[4] == first,
                "process audit summary contradicts recorded signals")


RHYTHM = b"simumonde-api-sinus-rhythm-transition-v1"
RHYTHM_COLUMNS = (b"oxygen-saturation:fraction", b"heart-rate:1/min",
                  b"mean-arterial-pressure:mmHg", b"cardiac-output:L/min", b"central-venous-pressure:mmHg",
                  b"stroke-volume:mL", b"reported-rhythm:model-category")
RHYTHMS = (b"normal-sinus", b"sinus-bradycardia", b"sinus-tachycardia", b"other-model-category")


def rhythm(lines, request):
    p, grid = neutral_timeline(request, (b"onset-ms", b"reset-ms"), horizon=420000)
    start, end = (time_value(p[k]) for k in (b"onset-ms", b"reset-ms"))
    require(0 < start < end and start in grid[1:-1] and end in grid[1:-1],
            "rhythm commands must lie on distinct sampled boundaries")
    header = lines[0].split(b"\t")
    onset, reset = str(start).encode(), str(end).encode()
    require(header[3:] == [onset, reset, b"20", b"sample-before-action", b"clinical-use-unsupported"]
            and lines[1].split(b"\t") == [b"commands", onset, b"sinus-tachycardia", reset,
                                               b"normal-sinus", b"no-ecg-or-treatment"]
            and lines[2].split(b"\t") == [b"columns", *RHYTHM_COLUMNS]
            and len(lines) == 3 + 2 * len(grid),
            "rhythm receipt does not match the fixed model or requested grid")
    traces = []
    for arm_index, arm in enumerate((b"reference", b"transition")):
        trace = []
        epoch = None
        for offset, raw in zip(grid, lines[3+arm_index*len(grid):3+(arm_index+1)*len(grid)]):
            row = raw.split(b"\t")
            require(len(row) == 11 and row[:3] == [b"observation", arm, str(offset).encode()]
                    and row[-1] in RHYTHMS, "invalid native rhythm observation")
            data = [numeric(v) for v in row[3:-1]]
            clock, saturation, rate, *_ = data
            if epoch is None:
                epoch = clock
            require(all(value >= 0 for value in data) and saturation <= 1 and rate > 0
                    and abs((clock - epoch) - offset/1000) <= 1e-8,
                    "invalid rhythm signals or simulation clock")
            trace.append((tuple(exact_float(v) for v in data), row[-1]))
        traces.append(trace)
    prefix = grid.index(start) + 1
    require(traces[0][:prefix] == traces[1][:prefix], "the no-command reference does not match the pre-command prefix")
    require(all(a[0][0] == b[0][0] for a,b in zip(*traces)), "native clocks do not match across the two arms")
    # Do not impose a rhythm or classify physiology by heart rate. A fixed
    # command or recovery window may not produce the same label on all profiles.


TIMELINE_COLUMNS = (
    b"oxygen-saturation:fraction", b"arterial-oxygen-partial-pressure:mmHg",
    b"venous-oxygen-partial-pressure:mmHg", b"arterial-carbon-dioxide-partial-pressure:mmHg",
    b"cardiac-output:L/min", b"pulmonary-ventilation:L/min", b"commanded-exercise:fraction",
    b"realized-work-rate:fraction-of-model-max", b"achieved-exercise:optional-fraction-of-command",
    b"metabolic-power:W",
)


def authored_timeline(lines, request):
    initial, commands, grid = timeline_request(request)
    header = lines[0].split(b"\t")
    require(len(header) == 8 and exact_float(numeric(header[3])) == exact_float(initial)
            and header[4:] == [b"20",str(len(commands)).encode(),b"sample-before-command",b"clinical-use-unsupported"]
            and lines[1] == b"reference\tindependent-native-no-command"
            and lines[2] == b"comparison\tmixed-program-not-isolated-effect"
            and lines[3].split(b"\t") == [b"columns",*TIMELINE_COLUMNS],
            "authored timeline result contract does not match request or limits")
    expected = len(commands) + len(grid)
    require(len(lines) == 4 + 2 * expected, "wrong authored command or observation count")
    wanted = {at: (kind, value) for at,kind,value in commands}
    observations = []
    for arm_i, arm in enumerate((b"reference",b"commanded")):
        arm_lines = iter(lines[4+arm_i*expected:4+(arm_i+1)*expected])
        kind_receipt = b"reference-no-action" if arm_i == 0 else b"accepted-by-model"
        arm_rows = []
        exercise = 0.0
        epoch = None
        for offset in grid:
            stamp = str(offset).encode()
            row = next(arm_lines).split(b"\t")
            require(len(row) == 14 and row[:3] == [b"observation",arm,stamp], "invalid timeline observation row")
            values = [numeric(v) for v in row[3:-2]] + [numeric(row[-1])]
            clock, saturation, arterial = values[:3]
            declared, actual, metabolic = values[-3:]
            if epoch is None:
                epoch = clock
            achieved = row[-2]
            require(all(v >= 0 for v in values) and saturation <= 1 and arterial > 0
                    and abs((clock - epoch) - offset/1000) <= 1e-8
                    and exact_float(declared) == exact_float(exercise) and 0 <= actual <= 1 and metabolic > 0
                    and (0 <= numeric(achieved) <= 1 if exercise > 0 else achieved == b"-"),
                    "invalid sampled model outputs or applied exercise accounting")
            arm_rows.append((tuple(exact_float(v) for v in values), achieved if achieved == b"-" else exact_float(numeric(achieved))))
            if offset in wanted:
                kind, value = wanted[offset]
                receipt = next(arm_lines).split(b"\t")
                require(len(receipt) == 6 and receipt[:4] == [b"command",arm,stamp,kind]
                        and receipt[5] == kind_receipt
                        and (receipt[4] == b"-" if value is None else exact_float(numeric(receipt[4])) == exact_float(value)),
                        "native acceptance does not match the ordered input command")
                if arm_i == 1 and kind == b"exercise-level":
                    exercise = value
        require(next(arm_lines,None) is None,"extra timeline observation or command")
        observations.append(arm_rows)
    ref, trial = observations
    require(all(a[0][0] == b[0][0] for a,b in zip(ref,trial,strict=True)), "the two native clocks differ")
    prefix = grid.index(commands[0][0])+1
    require(ref[:prefix] == trial[:prefix], "independent reference differs before the first command")
    return observations


def validate_timeline_extension_requests(short_request, long_request):
    """Check the exact sample prefix and causal plan before starting a solver."""
    _, short_commands, short_grid = timeline_request(short_request)
    _, long_commands, long_grid = timeline_request(long_request)
    cut = short_grid[-1]
    require(short_request.splitlines()[1:3] == long_request.splitlines()[1:3],
            "extended request changes the authored profile or initial state")
    require(len(short_grid) < len(long_grid) and long_grid[:len(short_grid)] == short_grid,
            "extended request changes the prefix observation grid")
    require([c for c in long_commands if c[0] <= cut] == short_commands,
            "extended request changes a control at or before the prefix boundary")
    return short_grid, short_commands


def verify_timeline_extension(short_request, short_result, long_request, long_result):
    """Match a completed authored Pulse prefix to a strictly extended request.

    Compare both recorded arms' sampled fields, in fallback-free authored
    order, after independently validating each complete recipe and result.
    This checks observations, not the native internal state or the origin of
    either receipt.
    """
    short_grid, short_commands = validate_timeline_extension_requests(short_request, long_request)
    cut = short_grid[-1]
    a, b = [result.splitlines() for result in (short_result, long_result)]
    require(all(lines and lines[0].split(b"\t")[:3]
                == [TIMELINE_RESULT, b"pulse-4.4.0", b"5e29e5b"] for lines in (a, b)),
            "extension comparison requires the exact authored Pulse result schema")
    short_arms = authored_timeline(a, short_request)
    long_arms = authored_timeline(b, long_request)
    for arm, prior, extended in zip(("reference", "commanded"), short_arms, long_arms, strict=True):
        for stamp, first, second in zip(short_grid, prior, extended[:len(short_grid)], strict=True):
            require(first == second, f"sampled {arm} prefix differs at {stamp} ms")
    return {"frontier_ms": cut, "matched_rows": 2 * len(short_grid),
            "matched_command_receipts": 2 * len(short_commands)}


def factorial_roles(factor):
    return (b"reference", factor+b"-only", b"virtual-support-only", b"both",
            factor+b"-without-support", factor+b"-with-support",
            b"support-without-"+factor, b"support-with-"+factor, b"difference-of-differences")


FACTORIAL_COLUMNS = b"columns\tms\tsignal\tunit\t" + b"\t".join(factorial_roles(b"exercise"))
FACTORIAL_FIELDS = (
    (b"oxygen-saturation",b"fraction"),(b"arterial-oxygen-partial-pressure",b"mmHg"),
    (b"arterial-carbon-dioxide-partial-pressure",b"mmHg"),(b"cardiac-output",b"L/min"),
    (b"pulmonary-ventilation",b"L/min"),(b"realized-work-rate",b"fraction-of-model-max"),
    (b"metabolic-power",b"W"),
)


def fictional_factorial(lines,request):
    initial,primary,level,support,grid,withdrawal=factorial_request(request)
    result = study_result_schema(request)
    require(result in (FACTORIAL_RESULT, SHUNT_FACTORIAL_RESULT), "unknown factorial result schema")
    factor = b"shunt" if result == SHUNT_FACTORIAL_RESULT else b"exercise"
    roles = factorial_roles(factor)
    extra=int(withdrawal is not None)
    require(len(lines)==6+extra+len(grid)*len(FACTORIAL_FIELDS),"wrong number of factorial observations")
    if withdrawal is not None:
        require(lines[2]==factor+f"-withdrawal\t{withdrawal}\tsupport-command-not-withdrawn".encode(),
                "unexpected exercise withdrawal or unsupported virtual support change")
    header=lines[0].split(b"\t")
    controls=lines[1].split(b"\t")
    require(header==[result,b"pulse-4.4.0",b"5e29e5b",b"20",
                     b"sample-before-command",b"fictional-model-only"]
            and len(controls)==5 and controls[0]==b"controls"
            and exact_float(numeric(controls[1]))==exact_float(initial)
            and controls[2]==str(primary).encode() and controls[4]==str(support).encode()
            and exact_float(numeric(controls[3]))==exact_float(level)
            and lines[2+extra]==b"arms\t"+b"\t".join(roles[:4])
            and lines[3+extra]==b"attribution\tmatched-model-contrast-not-clinical-effect"
            and lines[4+extra]==b"columns\tms\tsignal\tunit\t"+b"\t".join(roles)
            and lines[-1]==f"complete\t{len(grid)}\tno-patient-treatment-or-outcomes-inferred".encode(),
            "factorial receipt identity, units or scientific scope do not match")
    for line,(t,(name,unit)) in zip(lines[5+extra:-1],((t,ch) for t in grid for ch in FACTORIAL_FIELDS),strict=True):
        row=line.split(b"\t")
        require(len(row)==13 and row[:4]==[b"observed",str(t).encode(),name,unit],
                "unknown factorial observation time, identity or unit")
        values=list(map(numeric,row[4:]))
        a,b,c,d=values[:4]
        require(min(a,b,c,d)>=0 and (name not in (b"oxygen-saturation",b"realized-work-rate") or max(a,b,c,d)<=1)
                and (name not in (b"arterial-oxygen-partial-pressure",b"metabolic-power") or min(a,b,c,d)>0),
                "native factorial values outside their declared model ranges")
        expected=(b-a,d-c,c-a,d-b,(d-b)-(c-a))
        require(all(exact_float(v)==exact_float(x) for v,x in zip(values[4:],expected,strict=True)),
                "factorial contrast does not reproduce the four model observations")
        require((t>primary or (exact_float(a)==exact_float(b) and exact_float(c)==exact_float(d)))
                and (t>support or (exact_float(a)==exact_float(c) and exact_float(b)==exact_float(d))),
                "factorial arm changed before its first accepted control")


CARDIO_ARMS = (b"reference", b"pulmonary-only", b"renal-only", b"combined")
CARDIO_COLUMNS = (b"columns\tms\tsignal\tunit\treference\tpulmonary-only\trenal-only"
                  b"\tcombined\tcombined-minus-pulmonary-minus-renal-plus-reference")
CARDIO_PRESET_ARMS = (b"reference-no-preset", b"reference-fixed-preset",
                     b"combined-no-preset", b"combined-fixed-preset")
CARDIO_PRESET_COLUMNS = b"columns\tms\tsignal\tunit\t" + b"\t".join(CARDIO_PRESET_ARMS) + b"\tpreset-by-model-interaction"
CARDIO_SIGNED = dict(CARDIO_FIELDS[7:])


def multiphysiology(lines, request, *, preset=False):
    parsed = cardio_request(request, preset=preset)
    coefficients, onset, withdrawal, effort, grid, selected = parsed[:6]
    boundary = parsed[6] if preset else None
    kind = CARDIO_PRESET_RESULT if preset else CARDIO_RESULT
    arms = CARDIO_PRESET_ARMS if preset else CARDIO_ARMS
    columns = CARDIO_PRESET_COLUMNS if preset else CARDIO_COLUMNS
    extra = int(preset)
    fields = [(name, dict(CARDIO_FIELDS)[name]) for name in selected] if selected else list(CARDIO_FIELDS)
    require(len(lines) >= 8+extra and lines[0].split(b"\t") ==
            [kind, b"pulse-4.4.0", b"5e29e5b", b"sample-before-exercise-command",
             b"fictional-model-only"], "multi-condition scope or native identity mismatch")
    initial, window = (line.split(b"\t") for line in lines[1:3])
    require(len(initial) == 4 and initial[0] == b"initial-model"
            and all(exact_float(numeric(a)) == exact_float(b)
                    for a, b in zip(initial[1:], coefficients, strict=True))
            and len(window) == 4 and window[:3] == [b"exercise-window", str(onset).encode(), str(withdrawal).encode()]
            and exact_float(numeric(window[3])) == exact_float(effort)
            and lines[3+extra] == b"arms\t" + b"\t".join(arms)
            and lines[4+extra] == b"clock\tmatched-elapsed-not-identical-initial-state"
            and lines[5+extra] == b"renal-output-scope\tnative-signed-path-and-average-diagnostics-not-observed-kidney-function",
            "model input, clock or signed renal scope does not match")
    if preset:
        require(lines[3] == f"virtual-preset\t{boundary}\tfixed-model-only-no-care-settings".encode(),
                "unexpected virtual preset timestamp or model scope")
    start = 6+extra
    if selected:
        require(lines[start] == f"projection\trequest-selected\t{len(selected)}".encode(),
                "authored projection shape differs")
        start += 1
    signed = {name: [0]*4 for name, _ in fields if name in CARDIO_SIGNED}
    count = 4*len(signed) if selected else 4
    require(len(lines) == start + count + 2 + len(grid)*len(fields)
            and lines[start+count] == columns
            and lines[-1] == f"complete\t{len(grid)}\tno-patient-treatment-or-outcomes-inferred".encode(),
            "wrong four-arm result count, fields or completion")
    expected = ((t, name, unit) for t in grid for name, unit in fields)
    for line, (t, name, unit) in zip(lines[start+count+1:-1], expected, strict=True):
        row = line.split(b"\t")
        require(len(row) == 9 and row[:4] == [b"observed",str(t).encode(),name,unit],
                "unexpected observation time, order or unit")
        a,b,c,d,contrast = map(numeric, row[4:])
        arm = (a,b,c,d)
        if name in signed:
            for i, value in enumerate(arm):
                signed[name][i] += value < 0
        else:
            require(all(math.copysign(1,v) > 0 for v in arm)
                    and (name != b"oxygen-saturation" or max(arm) <= 1)
                    and (name not in (b"mean-arterial-pressure", b"arterial-oxygen-partial-pressure") or min(arm) > 0),
                    "observation outside bounded native scope")
        expected_contrast = (d-c)-(b-a) if preset else (d-b)-(c-a)
        require(exact_float(contrast) == exact_float(expected_contrast),
                "native interaction contrast does not reproduce the four observations")
        if preset and t <= boundary:
            require(exact_float(a) == exact_float(b) and exact_float(c) == exact_float(d),
                    "a virtual branch changed before its boundary")
    if selected:
        rows = [b"\t".join((b"negative-selected-native-renal-samples", branch, name, str(total).encode()))
                for name, counts in signed.items() for branch, total in zip(arms, counts, strict=True)]
    else:
        rows = [b"\t".join((b"negative-native-renal-samples", branch, *(str(signed[n][i]).encode() for n in CARDIO_SIGNED)))
                for i, branch in enumerate(arms)]
    require(lines[start:start+count] == rows, "negative signed model observations were omitted or replaced")


def multiphysiology_preset(lines, request):
    multiphysiology(lines, request, preset=True)


COPD_WINDOW_ARMS = (b"no-support", b"pulse-default-virtual-support-v1",
                    b"pulse-alternate-virtual-support-v1")
COPD_WINDOW_COLUMNS = (b"heart-rate:per-min", b"respiratory-rate:per-min", b"tidal-volume:mL",
                       b"expiratory-resistance:cmH2O.s/L", b"oxygen-saturation:fraction",
                       b"model-selection:id")


def copd_window(lines, request):
    """Check all three trajectories without assuming recovery or ranking."""
    at, on, off, grid = copd_window_request(request)
    size = 1+len(grid)
    require(len(lines) == 2+3*size, "wrong support-window observation count")
    header = lines[0].split(b"\t")
    require(header == [COPD_WINDOW_RESULT, b"pulse-4.4.0", b"5e29e5b",
                       *(str(t).encode() for t in (at,on,off)), b"20",
                       b"observed-before-actions", b"no-ranking", b"clinical-use-unsupported"]
            and lines[1].split(b"\t") == [b"columns", *COPD_WINDOW_COLUMNS],
            "support-window header does not match request or limits")
    recorded = []
    for index, arm in enumerate(COPD_WINDOW_ARMS):
        start = 2+index*size
        expected = b"no-support-window" if index == 0 else b"selection-observed-start-and-withdrawal"
        require(lines[start].split(b"\t") == [b"branch", arm, expected],
                "unknown, misplaced or unwitnessed support-window arm")
        trace, epoch = [], None
        for offset, raw in zip(grid,lines[start+1:start+size],strict=True):
            row = raw.split(b"\t")
            require(len(row) == 10 and row[:3] == [b"observation", arm, str(offset).encode()],
                    "support-window observation is not on the requested grid")
            values = [numeric(v) for v in row[3:9]]
            clock, heart, _, _, _, saturation = values
            if epoch is None:
                epoch = clock
            require(all(v >= 0 for v in values) and heart > 0 and saturation <= 1
                    and abs((clock-epoch)-offset/1000) <= 1e-8,
                    "invalid support-window clock or sampled value")
            selection = arm if on < offset <= off else COPD_WINDOW_ARMS[0]
            require(row[-1] == selection, "selection not observed on the causal support window")
            trace.append(tuple(exact_float(v) for v in values))
        recorded.append(trace)
    prefix = grid.index(on)+1
    reference = recorded[0]
    for trace in recorded[1:]:
        require(all(a[0] == b[0] for a,b in zip(reference,trace,strict=True)),
                "native clocks differ across support-window arms")
        require(reference[:prefix] == trace[:prefix],
                "independently initialized trajectories do not match through onset")


VALIDATORS = {
    AMBIENT: ambient, SHUNT: shunt, EXPOSURE: exposure, PROCESS_RESTORE: process_restore,
    COPD_WINDOW_RESULT: copd_window,
    RHYTHM: rhythm, TIMELINE_RESULT: authored_timeline, FACTORIAL_RESULT: fictional_factorial, SHUNT_FACTORIAL_RESULT: fictional_factorial,
    CARDIO_RESULT: multiphysiology, CARDIO_PRESET_RESULT: multiphysiology_preset,
}


def verified_study_long_rows(case_id, request, raw, selected=None):
    """Emit the explicitly modeled arm or contrast, not an outcome estimate."""
    if study_result_schema(request) != SHUNT_FACTORIAL_RESULT:
        return multiphysiology_long_rows(case_id, request, raw, selected)
    lines = raw[:-1].split(b"\n")
    fictional_factorial(lines, request)
    wanted = None if selected is None else set(selected)
    result = []
    actual = set()
    roles = factorial_roles(b"shunt")
    for line in lines:
        if not line.startswith(b"observed\t"):
            continue
        _, at, name, unit, *values = line.split(b"\t")
        actual.add(name)
        if wanted is not None and name not in wanted:
            continue
        for i, (role, value) in enumerate(zip(roles, values, strict=True)):
            value_type = (b"native-model-output" if i < 4 else
                          b"within-model-interaction" if i == 8 else b"within-model-contrast")
            result.append(b"\t".join((b"value", case_id, SHUNT_FACTORIAL_RESULT, at, name, unit,
                                       role, value, value_type, b"authored-model-shunt-not-disease-prognosis")))
    require(wanted is None or wanted <= actual, "signal absent in selected case")
    return result


def multiphysiology_long_rows(case_id, request, raw, selected=None):
    """Project rows only after verifying the original model and its full result."""
    lines = raw[:-1].split(b"\n")
    kind = lines[0].split(b"\t",1)[0]
    require(kind in (CARDIO_RESULT, CARDIO_PRESET_RESULT), "unsupported export result model")
    preset = kind == CARDIO_PRESET_RESULT
    multiphysiology(lines,request,preset=preset)
    arms = (CARDIO_PRESET_ARMS if preset else CARDIO_ARMS) + (b"model-interaction",)
    wanted = None if selected is None else set(selected)
    result = []
    actual = set()
    for line in lines:
        if not line.startswith(b"observed\t"):
            continue
        _,at,name,unit,*entries = line.split(b"\t")
        actual.add(name)
        if wanted is not None and name not in wanted:
            continue
        scope = b"signed-native-path-diagnostic" if name in CARDIO_SIGNED else b"bounded-model-observation"
        for i,(role,value) in enumerate(zip(arms,entries,strict=True)):
            value_type = b"within-model-interaction" if i==4 else b"native-model-output"
            result.append(b"\t".join((b"value",case_id,kind,at,name,unit,role,value,
                                        value_type,scope)))
    require(wanted is None or wanted <= actual,"signal absent in selected case")
    return result


def preset_timing_difference(early, late, first, second, earliest):
    """Check comparable complete traces before exposing numerical differences."""
    left = early[:-1].split(b"\n")
    right = late[:-1].split(b"\n")
    multiphysiology(left,first,preset=True)
    multiphysiology(right,second,preset=True)
    output = []
    left_rows = (line.split(b"\t")[1:] for line in left if line.startswith(b"observed\t"))
    right_rows = (line.split(b"\t")[1:] for line in right if line.startswith(b"observed\t"))
    for source,dest in zip(left_rows,right_rows,strict=True):
        require(source[:3]==dest[:3], "paired time, signal or unit differs")
        when,name,unit = source[:3]
        a,b = [list(map(numeric, row[3:])) for row in (source,dest)]
        require(all(exact_float(a[i])==exact_float(b[i]) for i in (0,2)),
                "no-preset controls do not reproduce the same trajectory")
        if int(when) <= earliest:
            require(all(exact_float(x)==exact_float(y) for x,y in zip(a,b,strict=True)),
                    "preset timing result changes before the first authored event")
        scope = b"signed-native-path-diagnostic" if name in CARDIO_SIGNED else b"bounded-model-observation"
        for i,channel in enumerate(CARDIO_PRESET_ARMS+(b"model-interaction",)):
            delta = b[i]-a[i]
            require(math.isfinite(delta),"nonfinite difference")
            output.append(b"\t".join((b"difference",when,name,unit,channel,source[3+i],dest[3+i],
                                       format(delta,".17g").encode(),scope)))
    return output
