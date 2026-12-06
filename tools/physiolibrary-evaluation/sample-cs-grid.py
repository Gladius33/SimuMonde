#!/usr/bin/env python3
"""Sample one trusted fixed, nonclinical FMI reference on exact output times."""
import argparse
import csv
import math
from pathlib import Path
import runpy
import tempfile
import xml.etree.ElementTree as ET
import zipfile

from project_trace import MODEL, SIGNALS, require

HERE=Path(__file__).resolve().parent
inspect=runpy.run_path(str(HERE/"run-component.py"))["copy_and_inspect"]
FACTORS=(1,4,20,80,400,2000)


def grid(factor):
    require(type(factor) is int and factor in FACTORS,"unsupported communication refinement")
    ticks=50*factor
    total=250*factor
    for i in range(total):
        start=i/ticks
        finish=(i+1)/ticks
        yield start,finish-start,finish if (i+1)%factor==0 else None


def sample(path,expected,factor):
    require(type(factor) is int and factor in FACTORS,"unsupported communication refinement")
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
        require(len(set(refs))==len(refs),"ambiguous component observation identities")
        source=root/"expanded"
        source.mkdir(mode=0o700)
        fmpy.extract(pinned,str(source))
        native=FMU2Slave(guid=model.guid,unzipDirectory=str(source),
                         modelIdentifier=model.coSimulation.modelIdentifier,instanceName="Windkessel_4element")
        rows=[]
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
            for start,dt,out in grid(factor):
                native.doStep(currentCommunicationPoint=start,communicationStepSize=dt,
                              noSetFMUStatePriorToCurrentPoint=True)
                if out is not None:
                    record(out)
            native.terminate()
        finally:
            native.freeInstance()
    require(len(rows)==251 and rows[-1][0]==5.,"incomplete fixed output grid")
    return rows


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("fmu",type=Path)
    parser.add_argument("--expect-sha256",required=True)
    parser.add_argument("--factor",required=True,type=int,choices=FACTORS)
    parser.add_argument("--csv",required=True,type=Path)
    a=parser.parse_args()
    try:
        require(not a.csv.exists() and not a.csv.is_symlink(),"output path already exists")
        rows=sample(a.fmu,a.expect_sha256,a.factor)
        with a.csv.open("x",encoding="ascii",newline="") as stream:
            writer=csv.writer(stream,lineterminator="\n")
            writer.writerow(("time",*SIGNALS))
            writer.writerows(rows)
    except (OSError,ValueError,TypeError,KeyError,ImportError,RuntimeError,zipfile.BadZipFile,ET.ParseError) as error:
        parser.exit(2,f"fixed FMI grid refused: {error}\n")


if __name__=="__main__":
    main()
