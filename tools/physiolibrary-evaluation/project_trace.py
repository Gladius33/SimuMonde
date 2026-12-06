"""Project exact OpenModelica and OMSimulator names for one fixed nonclinical fixture."""
import csv
import io
import math
import re
import xml.etree.ElementTree as ET

MODEL="Physiolibrary.Fluid.Examples.Windkessel_4element"
SIGNALS=("pressureMeasure.pressure","resistance.volumeFlowRate","resistance.q_in.p","resistance.q_out.p")
PREFIX="Windkessel_4element."
FIXED="veins.pressure_start"
MAX_CSV=16*1024**2
MAX_XML=2*1024**2
MAX_LOG=256*1024
NUMBER=rb"(?:[0-9]+(?:\.[0-9]+)?)(?:[eE][+-]?[0-9]+)?"
FIXED_OUTPUT=re.compile(rb"time=5(?:\.0+)?,veins\.pressure_start=("+NUMBER+rb")")


def require(ok,message):
    if not ok:
        raise ValueError(message)


def direct_outlet(init_xml,stdout):
    require(type(init_xml) is bytes and 0<len(init_xml)<=MAX_XML and b"<!DOCTYPE" not in init_xml
            and b"<!ENTITY" not in init_xml,"invalid compiled component metadata")
    root=ET.fromstring(init_xml)
    require(root.get("modelName")==MODEL,"unexpected direct component identity")
    selected={}
    for variable in root.findall(".//ScalarVariable"):
        name=variable.get("name")
        if name in (SIGNALS[-1],FIXED):
            require(name not in selected and variable.find("Real") is not None
                    and variable.find("Real").get("unit")=="Pa","wrong duplicate or non-SI outlet identity")
            selected[name]=variable
    require(set(selected)=={FIXED,SIGNALS[-1]},"missing compiler outlet alias evidence")
    out,target=selected[SIGNALS[-1]],selected[FIXED]
    require(out.get("alias")=="alias" and out.get("aliasVariable")==FIXED
            and target.get("variability")=="parameter" and target.get("alias")=="noAlias"
            and target.get("isValueChangeable")=="false" and target.find("Real").get("fixed")=="true",
            "outlet must alias the specified fixed calculated parameter")
    require(type(stdout) is bytes and 0<len(stdout)<=MAX_LOG and stdout.isascii(),"invalid runtime log")
    # Use the canonical calculated parameter emitted by the original runtime,
    # never nominal/start attributes or a value inferred from the flow equation.
    matches=[m for line in stdout.splitlines() if (m:=FIXED_OUTPUT.fullmatch(line))]
    require(len(matches)==1,"expected one direct runtime value for the canonical parameter")
    raw=matches[0][1].decode("ascii")
    value=float(raw)
    require(math.isfinite(value) and 0<=value<=1e8,"invalid direct outlet parameter")
    return raw


def reader(raw):
    require(type(raw) is bytes and 0<len(raw)<=MAX_CSV and raw.isascii(),"invalid native CSV bytes")
    data=csv.DictReader(io.StringIO(raw.decode("ascii")),strict=True)
    names=data.fieldnames or []
    require(len(names)==len(set(names)) and "time" in names,"ambiguous native CSV heading")
    return data,names


def numeric(row,cols):
    require(None not in row and all(type(row.get(c)) is str and
            0<len(row[c])<=64 and math.isfinite(float(row[c])) for c in cols),"invalid native numerical row")
    return [row[c] for c in cols]


def write_projection(raw, transport, outlet=None):
    data,names=reader(raw)
    output=io.StringIO()
    write=csv.writer(output,lineterminator="\n")
    if transport=="direct":
        require(type(outlet) is str and math.isfinite(float(outlet)),"direct outlet must be supplied by checked runtime metadata")
        keys=("time",*SIGNALS[:-1])
        require(all(c in names for c in keys),"missing direct measured components")
        write.writerow(("time",*SIGNALS))
        for row in data:
            if SIGNALS[-1] in names:
                require(float(row[SIGNALS[-1]])==float(outlet),"contradictory direct outlet columns")
            write.writerow([*numeric(row,keys),outlet])
    elif transport=="fmi2-cs":
        options=[(p,tuple(p+s for s in SIGNALS)) for p in ("",PREFIX)]
        candidates=[(p,cols) for p,cols in options if all(c in names for c in cols)]
        require(len(candidates)==1 and not any(c in names for p,cols in options if p!=candidates[0][0] for c in cols),
                "missing or mixed FMI trace signal namespace")
        keys=("time",*candidates[0][1])
        write.writerow(("time",*(PREFIX+s for s in SIGNALS)))
        for row in data:
            write.writerow(numeric(row,keys))
    else:
        raise ValueError("unexpected fixed transport")
    return output.getvalue().encode("ascii")
