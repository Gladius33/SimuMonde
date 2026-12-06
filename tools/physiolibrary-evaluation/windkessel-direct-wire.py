#!/usr/bin/env python3
"""Project only a separately verified direct capture into the fixed Rust reference wire."""
import argparse
import csv
import io
import math
from pathlib import Path
import re
import sys
import xml.etree.ElementTree as ET
import zipfile

from build_native_component import hash_bytes, read
from project_trace import MAX_CSV, MAX_LOG, MAX_XML, SIGNALS, direct_outlet, require, write_projection
from verify_native_build import check

SCHEMA="simumonde-windkessel-direct-wire-v1"
DIGEST=re.compile(r"[a-f0-9]{64}")


def project(raw,manifest_sha,artifact_sha):
    require(DIGEST.fullmatch(manifest_sha) and DIGEST.fullmatch(artifact_sha),"expected trusted capture identities")
    reader=csv.DictReader(io.StringIO(raw.decode("ascii")),strict=True)
    require(tuple(reader.fieldnames or ())==("time",*SIGNALS),"unexpected validated source projection")
    grid={}
    for row in reader:
        time=float(row["time"])
        values=tuple(float(row[field]) for field in SIGNALS)
        require(0<=time<=5 and all(math.isfinite(v) for v in values),"invalid direct observation")
        grid[round(time,9)]=values
    require(all(i/50 in grid for i in range(251)),"direct reference lacks a complete fixed grid")
    out=[f"{SCHEMA}\t{manifest_sha}\t{artifact_sha}\tfixed-educational-component-only",
         "units\telapsed-ms\tPa\tm3/s\tPa\tPa"]
    for i in range(251):
        out.append(f"sample\t{i*20}\t"+"\t".join(format(x,".17g") for x in grid[i/50]))
    out.append("complete\t251\tno-patient-treatment-or-outcomes")
    return ("\n".join(out)+"\n").encode("ascii")


def run(directory,manifest_sha,artifact_sha):
    proof=check(directory,manifest_sha)
    digests=proof["artifact_sha256"]
    require(digests["Windkessel_4element.fmu"]==artifact_sha,
            "direct capture does not correspond to the externally approved FMI artifact")
    data={name:read(directory/name,limit) for name,limit in (
        ("direct.csv",MAX_CSV),("direct-init.xml",MAX_XML),("direct-runtime.log",MAX_LOG))}
    require(all(hash_bytes(raw)==digests[name] for name,raw in data.items()),
            "direct artifact changed after provenance check")
    outlet=direct_outlet(data["direct-init.xml"],data["direct-runtime.log"])
    return project(write_projection(data["direct.csv"],"direct",outlet),manifest_sha,artifact_sha)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory",type=Path)
    parser.add_argument("--expect-manifest-sha256",required=True)
    parser.add_argument("--expect-artifact-sha256",required=True)
    a=parser.parse_args()
    try:
        result=run(a.directory,a.expect_manifest_sha256,a.expect_artifact_sha256)
        sys.stdout.buffer.write(result)
    except (OSError,ValueError,TypeError,KeyError,UnicodeError,csv.Error,zipfile.BadZipFile,ET.ParseError) as error:
        parser.exit(2,f"fixed direct reference refused: {error}\n")


if __name__=="__main__":
    main()
