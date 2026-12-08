#!/usr/bin/env python3
"""Read recorded fictional exercise observations; never run a model."""
import math
import re


SCHEMA = "simumonde-fictional-exercise-panel-result-v1"
BRANCHES = ("reference", "low", "high", "low-delta", "high-delta")
CHANNELS = ("hr", "rr", "map")
UNITS = ("1/min", "1/min", "mmHg")
COLUMNS = ["columns", "offset-ms", "clock-s", *(
    f"{branch}-{channel}:{unit}" for branch in BRANCHES
    for channel, unit in zip(CHANNELS, UNITS, strict=True)
)]
TOKEN = re.compile(r"[A-Za-z0-9][A-Za-z0-9._+\-]{0,62}")
NUM = re.compile(r"-?(?:0|[1-9][0-9]{0,31})(?:\.[0-9]{1,40})?(?:[eE][+-]?[0-9]{1,3})?")


def require(ok, message):
    if not ok:
        raise ValueError(message)


def numeric(value):
    require(NUM.fullmatch(value), "invalid observation number")
    number = float(value)
    require(math.isfinite(number), "nonfinite observation")
    return number


def project(output, document):
    """Project the exact authored order and retain native decimal spellings."""
    require(type(output) is str and 0 < len(output) <= 32768 and output.isascii()
            and output.endswith("\n") and "\r" not in output, "invalid panel output framing")
    lines = iter(output[:-1].split("\n"))
    engine = document["engine"]
    route = next(lines, "").split("\t")
    require(len(route) == 5 and route[:2] == ["simumonde-fictional-study-route-v1", engine]
            and route[3:] == ["native-result", "no-fallback-no-coupling"], "not the declared native route")
    head = next(lines, "").split("\t")
    require(len(head) == 5 and head[:2] == [SCHEMA, engine] and TOKEN.fullmatch(head[2])
            and re.fullmatch(r"[1-9][0-9]{0,5}", head[3])
            and head[4] == "boundary-observed-before-control", "incorrect native panel identity")
    start, stop = document["window_ms"]
    controls = next(lines, "").split("\t")
    require(len(controls) == 5 and controls[:3] == ["controls", str(start), str(stop)]
            and [numeric(x) for x in controls[3:]] == [numeric(x) for x in document["control_levels"]],
            "recorded control differs from authored panel")
    require(next(lines, "").split("\t") == COLUMNS, "unexpected measurements or units")
    grid = document["sample_ms"]
    subjects = []
    for subject in document["subjects"]:
        label = subject["label"]
        require(next(lines, "") == "case\t" + label, "recorded subject order or label differs")
        samples, previous_clock = [], None
        for expected in grid:
            fields = next(lines, "").split("\t")
            require(len(fields) == 18 and fields[:2] == ["sample", str(expected)],
                    "observations did not follow the exact authored sample grid")
            clock, *values = map(numeric, fields[2:])
            require(previous_clock is None or clock > previous_clock, "nonincreasing native clock")
            previous_clock = clock
            require(all(values[arm * 3 + j] - values[j] == values[(arm + 2) * 3 + j]
                        for arm in (1, 2) for j in range(3)), "inconsistent within-profile difference")
            rows = {branch:dict(zip(CHANNELS, fields[3+i*3:6+i*3], strict=True))
                    for i,branch in enumerate(BRANCHES)}
            samples.append({"offset_ms":expected,"reference_native_clock_s":fields[2],**rows})
        subjects.append({"label":label,"samples":samples})
    require(next(lines, "") == f"complete\t2\t{len(grid)}\twithin-profile-only-no-clinical-inference"
            and next(lines, None) is None, "incomplete or extended native output")
    return {"selected_engine":engine,"native_revision":head[2],"native_step_ms":int(head[3]),
            "window_ms":[start,stop],"control_levels":document["control_levels"],
            "units":dict(zip(CHANNELS, UNITS, strict=True)),
            "sampling":"boundary-observed-before-control","subjects":subjects}
