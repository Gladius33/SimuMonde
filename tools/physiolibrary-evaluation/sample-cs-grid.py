#!/usr/bin/env python3
"""Sample one trusted fixed, nonclinical FMI reference on exact output times."""
import argparse
import csv
from hashlib import sha256
import json
import math
from pathlib import Path
import runpy
import tempfile
from time import perf_counter_ns
import xml.etree.ElementTree as ET
import zipfile

from project_trace import MODEL, SIGNALS, require
import phase_schedule

HERE=Path(__file__).resolve().parent
inspect=runpy.run_path(str(HERE/"run-component.py"))["copy_and_inspect"]
FACTORS=(1,4,20,80,400,2000,4000)
AUDIT_SCHEMA="simumonde-windkessel-cs-fixed-observations-v1"


def grid(factor):
    require(type(factor) is int and factor in FACTORS,"unsupported communication refinement")
    ticks=50*factor
    total=250*factor
    for i in range(total):
        start=i/ticks
        finish=(i+1)/ticks
        yield start,finish-start,finish if (i+1)%factor==0 else None


def sample(path,expected,factor,policy):
    require(type(factor) is int and factor in FACTORS and policy in ("uniform","known-periodic-boundaries"),
            "unsupported communication refinement")
    if policy!="uniform":
        require(factor in phase_schedule.PHASE_FACTORS,"unsupported phase-aware base factor")
    with tempfile.TemporaryDirectory(prefix="simumonde-wind-cs-") as work:
        root=Path(work)
        pinned=root/"Windkessel_4element.fmu"
        inspect(path,pinned,expected)
        # Import no optional native wrapper until a known artifact has passed checks.
        import fmpy
        from fmpy.fmi2 import FMU2Slave
        require(fmpy.__version__=="0.3.27","unexpected locally approved FMI binding version")
        model=fmpy.read_model_description(pinned,validate=True)
        require(model.modelName==MODEL and model.coSimulation is not None,"unexpected FMI co-simulation component")
        names={v.name:v for v in model.modelVariables}
        refs=[names[s].valueReference for s in SIGNALS]
        if policy!="uniform":
            phase_schedule.validate_parameters(model.modelVariables)
        require(len(set(refs))==len(refs),"ambiguous component observation identities")
        source=root/"expanded"
        source.mkdir(mode=0o700)
        fmpy.extract(pinned,str(source))
        native=FMU2Slave(guid=model.guid,unzipDirectory=str(source),
                         modelIdentifier=model.coSimulation.modelIdentifier,instanceName="Windkessel_4element")
        rows=[]
        calls=0
        native.instantiate(visible=False,loggingOn=False)
        try:
            native.setupExperiment(tolerance=1e-10,startTime=0.,stopTime=5.)
            native.enterInitializationMode()
            native.exitInitializationMode()

            def record(time):
                values=list(native.getReal(refs))
                require(len(values)==4 and all(math.isfinite(v) for v in values),"invalid observed mathematical signal")
                rows.append([time,*values])

            record(0.)
            choose=grid if policy=="uniform" else phase_schedule.phase_grid
            for start,dt,out in choose(factor):
                native.doStep(currentCommunicationPoint=start,communicationStepSize=dt,
                              noSetFMUStatePriorToCurrentPoint=True)
                calls+=1
                if out is not None:
                    record(out)
            native.terminate()
        finally:
            native.freeInstance()
    require(len(rows)==251 and rows[-1][0]==5.,"incomplete fixed output grid")
    return rows,calls


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("fmu",type=Path)
    parser.add_argument("--expect-sha256",required=True)
    parser.add_argument("--factor",required=True,type=int,choices=FACTORS)
    parser.add_argument("--csv",required=True,type=Path)
    parser.add_argument("--audit",type=Path)
    parser.add_argument("--policy",choices=("uniform","known-periodic-boundaries"),default="uniform")
    a=parser.parse_args()
    try:
        require(not a.csv.exists() and not a.csv.is_symlink()
                and (a.audit is None or (not a.audit.exists() and not a.audit.is_symlink()
                                         and a.audit.absolute()!=a.csv.absolute())),"output path already exists or aliases")
        started=perf_counter_ns()
        rows,calls=sample(a.fmu,a.expect_sha256,a.factor,a.policy)
        elapsed=perf_counter_ns()-started
        with a.csv.open("x",encoding="ascii",newline="") as stream:
            writer=csv.writer(stream,lineterminator="\n")
            writer.writerow(("time",*SIGNALS))
            writer.writerows(rows)
        if a.audit is not None:
            evidence={"schema":AUDIT_SCHEMA,"factor":a.factor,"native_do_step_calls":calls,
                      "output_rows":len(rows),"fmu_sha256":a.expect_sha256,"observations_sha256":sha256(a.csv.read_bytes()).hexdigest(),
                      "execution_ns":elapsed,"timing_scope":"one-local-call-not-a-throughput-promise","clinical_validation":False}
            if a.policy!="uniform":
                evidence.update(schema=phase_schedule.AUDIT_SCHEMA,policy=a.policy,
                                fixture_timing_parameters_checked=True,guard_microseconds=phase_schedule.GUARD_MICROSECONDS)
            with a.audit.open("x",encoding="ascii") as stream:
                json.dump(evidence,stream,sort_keys=True,separators=(",",":"),allow_nan=False)
                stream.write("\n")
    except (OSError,ValueError,TypeError,KeyError,ImportError,RuntimeError,zipfile.BadZipFile,ET.ParseError) as error:
        parser.exit(2,f"fixed FMI grid refused: {error}\n")


if __name__=="__main__":
    main()
