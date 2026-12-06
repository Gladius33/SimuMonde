"""Recheck fixed observations from the bounded fine-communication experiment."""
import csv
from hashlib import sha256
import io
import json
from pathlib import Path
import runpy

from diagnose_projection import FLOW_LIMIT, GRID, PRESSURE_LIMIT, checked_trace
from project_trace import require, write_projection
import phase_schedule

_native=runpy.run_path(str(Path(__file__).with_name("sample-cs-grid.py")))
FACTORS=_native["FACTORS"]
AUDIT_SCHEMA=_native["AUDIT_SCHEMA"]


def case(direct,observed,audit,fmu_sha,with_phase=False):
    require(type(audit) is bytes and 0<len(audit)<=4096 and audit.isascii(),"invalid numerical measurement record")
    record=json.loads(audit)
    require(type(record) is dict,"unexpected native measurement record")
    schema=record.get("schema")
    require(schema==AUDIT_SCHEMA or (with_phase and schema==phase_schedule.AUDIT_SCHEMA),
            "unexpected native measurement record or phase policy not selected")
    factor=record["factor"]
    require(type(factor) is int and factor in FACTORS,"unsupported communication factor")
    policy="uniform"
    calls=250*factor
    if schema==phase_schedule.AUDIT_SCHEMA:
        policy="known-periodic-boundaries"
        require(record.get("policy")==policy and record.get("fixture_timing_parameters_checked") is True
                and record.get("guard_microseconds")==phase_schedule.GUARD_MICROSECONDS,
                "phase measurement lacks its verified fixture timing")
        calls=len(phase_schedule.timeline(factor))-1
    require(record.get("native_do_step_calls")==calls
            and record.get("output_rows")==251 and type(record.get("execution_ns")) is int and record["execution_ns"]>0
            and record.get("fmu_sha256")==fmu_sha and record.get("observations_sha256")==sha256(observed).hexdigest()
            and record.get("clinical_validation") is False
            and record.get("timing_scope")=="one-local-call-not-a-throughput-promise",
            "inconsistent trusted fixture, sample, or measurement scope")
    native=write_projection(observed,"fmi2-cs")
    reader=csv.DictReader(io.StringIO(native.decode("ascii")),strict=True)
    require(tuple(float(row["time"]) for row in reader)==GRID,"native output does not cover the exact fixed grid")
    direct_metadata,ref=checked_trace(direct,"direct")
    native_metadata,other=checked_trace(native,"fmi2-cs")
    require(all(t in ref and t in other for t in GRID),"incomplete fixed comparison grid")
    p=max((abs(ref[t][0]-other[t][0]),t) for t in GRID)
    q=max((abs(ref[t][1]-other[t][1]),t) for t in GRID)
    return {"factor":factor,"policy":policy,"base_communication_step_seconds":0.02/factor,
            "reported_native_calls":record["native_do_step_calls"],
            "observed_grid_points":251,"native_execution_ns":record["execution_ns"],
            "max_pressure_difference_Pa":p[0],"worst_pressure_time_seconds":p[1],
            "max_volume_flow_difference_m3_s":q[0],"worst_volume_flow_time_seconds":q[1],
            "direct_conductor_residual_m3_s":direct_metadata["max_conductor_residual_m3_s"],
            "fmi_conductor_residual_m3_s":native_metadata["max_conductor_residual_m3_s"],
            "numerical_regression_accepted":p[0]<=PRESSURE_LIMIT and q[0]<=FLOW_LIMIT}
