#!/usr/bin/env python3
"""Privately compare the bounded upstream PhysiCell tissue reference twice."""
import argparse
import json
import math
import os
from pathlib import Path
import subprocess
import tempfile

from fixture_runtime import (BINARY_MAX, CONFIG_MAX, CONFIG_SHA, DATES, REVISION, SCOPE, SEED, SHA,
                             fixed_settings, read_regular, require, run_once, sha)
from sample_observations import MESH, observe_directory

SCHEMA="simumonde-physicell-fictional-fixture-receipt-v1"
LIMIT=16384
FIELDS={"elapsed_simulation_minutes","total_agents","dead_agents","live_agents","mesh_columns",
        "native_oxygen_scalar_min","native_oxygen_scalar_max","oxygen_scalar_unit",
        "cell_matrix_sha256","field_matrix_sha256"}


def canonical(value):
    return (json.dumps(value,separators=(",",":"),sort_keys=True,allow_nan=False)+"\n").encode("ascii")


def unique(pairs):
    out={}
    for key,v in pairs:
        require(key not in out,"duplicate private receipt field")
        out[key]=v
    return out


def verify(body):
    require(isinstance(body,bytes) and 0<len(body)<=LIMIT and body.isascii(),"invalid bounded private receipt")
    raw=json.loads(body,object_pairs_hook=unique)
    require(isinstance(raw,dict) and set(raw)=={"schema","scope","revision","source_xml_sha256","prepared_xml_sha256",
            "binary_sha256","seed","threads","observations"}
            and raw["schema"]==SCHEMA and raw["scope"]==SCOPE and raw["revision"]==REVISION
            and raw["source_xml_sha256"]==CONFIG_SHA and raw["seed"]==SEED and type(raw["threads"]) is int and raw["threads"]==1
            and all(isinstance(raw[k],str) and SHA.fullmatch(raw[k]) for k in ("prepared_xml_sha256","binary_sha256"))
            and canonical(raw)==body,"private receipt identity or scope differs")
    checked_observations(raw["observations"],DATES)
    return raw


def checked_observations(rows,dates):
    require(isinstance(rows,list) and len(rows)==len(dates),"missing fictional snapshots")
    for row,t in zip(rows,dates,strict=True):
        require(isinstance(row,dict) and set(row)==FIELDS and type(row["elapsed_simulation_minutes"]) is int
                and row["elapsed_simulation_minutes"]==t and row["mesh_columns"]==MESH
                and row["oxygen_scalar_unit"]=="fixture-native-no-medical-interpretation",
                "unexpected fictional observation shape")
        total,dead,live=(row[k] for k in ("total_agents","dead_agents","live_agents"))
        require(all(type(v) is int for v in (total,dead,live))
                and 0<total<=4096 and 0<=dead<=total and live+dead==total,"inconsistent fixture population")
        values=(row["native_oxygen_scalar_min"],row["native_oxygen_scalar_max"])
        require(all(type(v) in (float,int) and 0<=v<=1000 and math.isfinite(v) for v in values)
                and values[0]<=values[1],"inconsistent fixture scalar bounds")
        require(all(isinstance(row[k],str) and SHA.fullmatch(row[k])
                    for k in ("cell_matrix_sha256","field_matrix_sha256")),"unrecognized private observation digest")
    return rows


def capture(program,binary_sha,upstream_config):
    require(isinstance(binary_sha,str) and SHA.fullmatch(binary_sha),"expected trusted local executable digest")
    binary=read_regular(program,BINARY_MAX,binary_sha)
    config=fixed_settings(read_regular(upstream_config,CONFIG_MAX,CONFIG_SHA))
    with tempfile.TemporaryDirectory(prefix="simumonde-physicell-fixture-") as directory:
        root=Path(directory)
        first=observe_directory(run_once(binary,config,root/"first"))
        other=observe_directory(run_once(binary,config,root/"second"))
    require(first==other,"the two bound native runs did not reproduce their numeric snapshots byte-for-byte")
    body=canonical({"schema":SCHEMA,"scope":SCOPE,"revision":REVISION,"source_xml_sha256":CONFIG_SHA,
                    "prepared_xml_sha256":sha(config),"binary_sha256":binary_sha,"seed":SEED,"threads":1,
                    "observations":first})
    verify(body)
    return body


def publish_new(path, body):
    require(not os.path.lexists(path),"output already exists")
    temp=None
    try:
        with tempfile.NamedTemporaryFile(dir=path.parent,delete=False) as handle:
            temp=Path(handle.name)
            handle.write(body)
            handle.flush()
            os.fsync(handle.fileno())
        os.link(temp,path)
    finally:
        if temp is not None:
            temp.unlink(missing_ok=True)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action",choices=("capture","verify","recompute"))
    parser.add_argument("receipt",type=Path)
    parser.add_argument("--receipt-sha256")
    parser.add_argument("--binary",type=Path)
    parser.add_argument("--binary-sha256")
    parser.add_argument("--upstream-config",type=Path)
    args=parser.parse_args()
    try:
        native=args.action!="verify"
        require(all((value is not None)==native for value in (args.binary,args.binary_sha256,args.upstream_config)),
                "native operation alone accepts pinned operator inputs")
        if args.action=="capture":
            require(args.receipt_sha256 is None and not os.path.lexists(args.receipt),"expected a new private receipt")
            body=capture(args.binary,args.binary_sha256,args.upstream_config)
            publish_new(args.receipt,body)
        else:
            require(isinstance(args.receipt_sha256,str) and SHA.fullmatch(args.receipt_sha256),
                    "independently trusted private receipt digest required")
            body=read_regular(args.receipt,LIMIT,args.receipt_sha256)
            verify(body)
            if args.action=="recompute":
                require(capture(args.binary,args.binary_sha256,args.upstream_config)==body,
                        "native receipt did not reproduce")
        parsed=verify(body)
        print(canonical(dict(parsed,receipt_sha256=sha(body),operation=args.action,native_executed=native,
                             native_runs=2 if native else 0,clinical_validation=False,
                             treatment_modeled=False,vendor_assets_bundled=False)).decode("ascii").strip())
    except (OSError,ValueError,TypeError,KeyError,RecursionError,subprocess.SubprocessError) as error:
        parser.exit(2,f"private tissue fixture refused: {error}\n")


if __name__=="__main__":
    main()
