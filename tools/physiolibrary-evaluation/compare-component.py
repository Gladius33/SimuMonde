#!/usr/bin/env python3
"""Compare the direct and FMI-CS forms of one optional component example."""
import argparse
import csv
import json
from pathlib import Path
import runpy

trace_contract = runpy.run_path(str(Path(__file__).with_name("check-trace.py")))
MODEL = trace_contract["MODEL"]
check_trace = trace_contract["check_trace"]
PRESSURE_LIMIT_PA = 1.0
FLOW_LIMIT_M3_S = 1e-8


def compare(direct_path, fmu_path):
    a, direct = check_trace(direct_path, "direct")
    b, fmu = check_trace(fmu_path, "fmi2-cs")
    grid = [i / 50 for i in range(251)]
    if not all(t in direct and t in fmu for t in grid):
        raise ValueError("incomplete-comparison-grid")
    dp = max(abs(direct[t][0] - fmu[t][0]) for t in grid)
    dq = max(abs(direct[t][1] - fmu[t][1]) for t in grid)
    if dp > PRESSURE_LIMIT_PA or dq > FLOW_LIMIT_M3_S:
        raise ValueError("out-of-regression-bounds")
    return {
        "scope": "simumonde-optional-component-numerical-comparison-v1",
        "model": MODEL, "common_grid_points": len(grid),
        "comparison_is_clinical_validation": False,
        "max_pressure_difference_Pa": dp, "pressure_bound_Pa": PRESSURE_LIMIT_PA,
        "max_volume_flow_difference_m3_s": dq, "volume_flow_bound_m3_s": FLOW_LIMIT_M3_S,
        "direct_trace_sha256": a["trace_sha256"], "fmi_trace_sha256": b["trace_sha256"],
        "providers_coupled": False,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("direct_trace", type=Path)
    parser.add_argument("fmi_trace", type=Path)
    args = parser.parse_args()
    try:
        result = compare(args.direct_trace, args.fmi_trace)
    except (OSError, ValueError, UnicodeError, csv.Error):
        parser.exit(2, "component-comparison-refused\n")
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
