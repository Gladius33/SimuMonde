"""Measure the fixed fixture against the original predeclared component bounds."""
import csv
import io
from pathlib import Path
import runpy
import tempfile

from project_trace import MODEL, require

HERE=Path(__file__).resolve().parent
trace_contract=runpy.run_path(str(HERE/"check-trace.py"))
reference=runpy.run_path(str(HERE/"compare-component.py"))
PRESSURE_LIMIT=reference["PRESSURE_LIMIT_PA"]
FLOW_LIMIT=reference["FLOW_LIMIT_M3_S"]
GRID=tuple(i/50 for i in range(251))
STEP_TO_ROWS={"0.02":251,"0.005":1001}


def checked_trace(raw,transport):
    with tempfile.TemporaryDirectory(prefix="simumonde-wind-numeric-") as work:
        path=Path(work)/"trace.csv"
        with path.open("xb") as file:
            file.write(raw)
        return trace_contract["check_trace"](path,transport)


def confirm_declared_communication_grid(raw,step):
    require(type(step) is str and step in STEP_TO_ROWS,"unsupported communication step")
    quantum=float(step)
    needle=STEP_TO_ROWS[step]
    table=csv.DictReader(io.StringIO(raw.decode("ascii")),strict=True)
    observed={round(float(row["time"]),9) for row in table}
    expected={round(i*quantum,9) for i in range(needle)}
    require(expected.issubset(observed),"declared native communication grid not verified")
    return needle


def diagnose(direct,fmi,step):
    a,d=checked_trace(direct,"direct")
    b,c=checked_trace(fmi,"fmi2-cs")
    require(all(t in d and t in c for t in GRID),"incomplete fixed comparison grid")
    coverage=confirm_declared_communication_grid(fmi,step)
    pressure=max((abs(d[t][0]-c[t][0]),t) for t in GRID)
    volume=max((abs(d[t][1]-c[t][1]),t) for t in GRID)
    accepted=pressure[0]<=PRESSURE_LIMIT and volume[0]<=FLOW_LIMIT
    return {"scope":"fixed-windkessel-portability-diagnostic-only","model":MODEL,
            "original_bounds":{"pressure_Pa":PRESSURE_LIMIT,"volume_flow_m3_s":FLOW_LIMIT},
            "grid_points":len(GRID),"declared_communication_step_seconds":step,
            "verified_communication_grid_points":coverage,
            "max_pressure_difference_Pa":pressure[0],"worst_pressure_time_seconds":pressure[1],
            "max_volume_flow_difference_m3_s":volume[0],"worst_volume_flow_time_seconds":volume[1],
            "direct_conductor_residual_m3_s":a["max_conductor_residual_m3_s"],
            "fmi_conductor_residual_m3_s":b["max_conductor_residual_m3_s"],
            "duplicate_times_use_last_observed_row":True,
            "numerical_regression_accepted":accepted,"clinical_validation":False,
            "state_shared_with_other_provider":False}
