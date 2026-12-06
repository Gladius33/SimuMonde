#!/usr/bin/env python3
"""Verify a private fixed educational component capture without loading native code."""
import argparse
import csv
import json
from pathlib import Path
import re
import tempfile
import xml.etree.ElementTree as ET
import zipfile

from build_native_component import INSPECT, MAX_FMU, VERSION, hash_bytes, read
from diagnose_projection import checked_trace
from pinned_build_inputs import CHEMICAL, MODEL, MSL, PHYSIO
from project_trace import MAX_CSV, MAX_LOG, MAX_XML, direct_outlet, require, write_projection

SIZES={"direct.csv":MAX_CSV,"direct-init.xml":MAX_XML,"direct-runtime.log":MAX_LOG,"Windkessel_4element.fmu":MAX_FMU}


def check(directory,expected):
    require(type(expected) is str and re.fullmatch(r"[a-f0-9]{64}",expected),"trusted manifest SHA-256 required")
    require(directory.is_dir() and not directory.is_symlink()
            and set(p.name for p in directory.iterdir())==set(SIZES)|{"private-build.json"},
            "unexpected private build members")
    manifest_raw=read(directory/"private-build.json",8192)
    require(hash_bytes(manifest_raw)==expected,"private manifest does not match the trusted digest")
    manifest=json.loads(manifest_raw)
    require(type(manifest) is dict and manifest.get("schema")=="simumonde-private-windkessel-build-v1"
            and manifest.get("model")==MODEL and manifest.get("compiler_version")==VERSION.decode()
            and manifest.get("direct_repeat_byte_identical") is True
            and manifest.get("reproducible_export_archive_bytes_claimed") is False
            and manifest.get("numeric_regression_already_qualified") is False
            and manifest.get("vendor_artifacts_distributed") is False
            and manifest.get("clinical_validation") is False,"unexpected private build identity or scope")
    revisions={"standard_library":MSL,"component_library":PHYSIO,"required_companion_library":CHEMICAL}
    require({k:v["revision"] for k,v in manifest["source_records"].items()}==revisions,
            "private source revisions do not match the fixed component")
    data={name:read(directory/name,limit) for name,limit in SIZES.items()}
    digests={k:hash_bytes(v) for k,v in data.items()}
    require(digests==manifest["artifacts"],"private native reference artifact digest differs")
    with tempfile.TemporaryDirectory(prefix="simumonde-private-wind-verification-") as directory:
        root=Path(directory)
        fmu=root/"reference.fmu"
        with fmu.open("xb") as file:
            file.write(data["Windkessel_4element.fmu"])
        INSPECT(fmu,root/"metadata-only.fmu",digests["Windkessel_4element.fmu"])
    outlet=direct_outlet(data["direct-init.xml"],data["direct-runtime.log"])
    projection=write_projection(data["direct.csv"],"direct",outlet)
    require(hash_bytes(projection)==manifest["direct_projection_sha256"],"private direct numerical projection changed")
    result,_=checked_trace(projection,"direct")
    return {"schema":"simumonde-private-windkessel-build-verification-v1","manifest_sha256":expected,
            "artifact_sha256":digests,"direct_trace_grid_times":result["unique_times"],
            "compiler_version":manifest["compiler_version"],"native_executed":False,
            "authentic_native_origin_established":False,"clinical_validation":False,
            "numeric_regression_qualified":False}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory",type=Path)
    parser.add_argument("--expect-manifest-sha256",required=True)
    args=parser.parse_args()
    try:
        print(json.dumps(check(args.directory,args.expect_manifest_sha256),sort_keys=True,allow_nan=False))
    except (OSError,ValueError,TypeError,KeyError,UnicodeError,csv.Error,ET.ParseError,zipfile.BadZipFile) as error:
        parser.exit(2,f"private component capture refused: {error}\n")


if __name__=="__main__":
    main()
