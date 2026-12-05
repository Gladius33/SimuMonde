#!/usr/bin/env python3
"""Check a bounded, non-clinical Physiolibrary Windkessel reference trace."""
import argparse
import csv
from hashlib import sha256
import io
import json
import math
from pathlib import Path

MODEL = "Physiolibrary.Fluid.Examples.Windkessel_4element"
PREFIX = {"direct": "", "fmi2-cs": "Windkessel_4element."}
SIGNALS = (
    "pressureMeasure.pressure",
    "resistance.volumeFlowRate",
    "resistance.q_in.p",
    "resistance.q_out.p",
)
MAX_CSV_BYTES = 16 * 1024**2
CONDUCTANCE = 8.1006650191331e-9
MAX_RESIDUAL = 1e-11


def check_trace(path, transport):
    with path.open("rb") as stream:
        raw = stream.read(MAX_CSV_BYTES + 1)
    if not raw or len(raw) > MAX_CSV_BYTES:
        raise ValueError("invalid-trace-size")
    reader = csv.DictReader(io.StringIO(raw.decode("ascii")), strict=True)
    names = reader.fieldnames or []
    cols = ("time", *(PREFIX[transport] + name for name in SIGNALS))
    if len(set(names)) != len(names) or not set(cols).issubset(names):
        raise ValueError("missing-or-duplicate-trace-columns")
    times = set()
    prior = -1.0
    residual = 0.0
    count = 0
    rows = {}
    for row in reader:
        if None in row or any(row[key] is None for key in cols):
            raise ValueError("invalid-trace-row")
        time, pressure, flow, inlet, outlet = [float(row[key]) for key in cols]
        if not all(map(math.isfinite, (time, pressure, flow, inlet, outlet))):
            raise ValueError("nonfinite-trace")
        if not 0 <= time <= 5 or time < prior or count >= 4096:
            raise ValueError("invalid-trace-clock")
        residual = max(residual, abs(flow - CONDUCTANCE * (inlet - outlet)))
        prior = time
        times.add(time)
        rows[round(time, 9)] = (pressure, flow)
        count += 1
    if 0 not in times or prior != 5 or len(times) < 251:
        raise ValueError("incomplete-trace")
    if residual > MAX_RESIDUAL:
        raise ValueError("conductor-equation-mismatch")
    result = {
        "scope": "simumonde-optional-component-trace-v1",
        "model": MODEL, "transport": transport,
        "duration_seconds": 5, "rows": count, "unique_times": len(times),
        "pressure_unit": "Pa", "volume_flow_unit": "m3/s",
        "max_conductor_residual_m3_s": residual, "trace_sha256": sha256(raw).hexdigest(),
        "clinical_validation": False,
    }
    return result, rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("transport", choices=PREFIX)
    parser.add_argument("trace", type=Path)
    args = parser.parse_args()
    try:
        result, _ = check_trace(args.trace, args.transport)
    except (OSError, ValueError, UnicodeError, csv.Error):
        parser.exit(2, "component-trace-refused\n")
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
