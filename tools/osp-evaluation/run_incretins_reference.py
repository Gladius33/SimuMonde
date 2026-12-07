"""Numerical comparison within one pinned published PK/PD model, not clinical advice."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from hashlib import sha256
import json
import math
from pathlib import Path
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
import zipfile

from incretins_reference import ARCHIVE_SHA256, BRANCH_PINS, PATHS, SOURCE_SHA256, read_source, replace_input, require
from private_osp_runtime import PACKAGE_SHA256, stage


def trace(payload):
    require(0 < len(payload) <= 90_001)
    doc = json.loads(payload)
    require(type(doc) is dict and set(doc)=={"times","observed","tolerance_reduced"}
            and doc["tolerance_reduced"] is False)
    times = doc["times"]
    require(type(times) is list and len(times)==461 and times[0]==0
            and all(type(x) in (float,int) and math.isfinite(x) for x in times)
            and all(a < b for a,b in zip(times,times[1:])))
    observed = doc["observed"]
    require(type(observed) is dict and set(observed)==set(PATHS))
    for k,row in observed.items():
        require(type(row) is dict and set(row)=={"unit","data"} and row["unit"]==PATHS[k][1])
        seq = row["data"]
        require(type(seq) is list and len(seq)==len(times)
                and all(type(x) in (float,int) and math.isfinite(x) and x >= 0 for x in seq))
    return times, {k: v["data"] for k,v in observed.items()}


def contrast(control, alternative):
    times, first = trace(control)
    other_times, second = trace(alternative)
    require(times==other_times)
    require(all(a[0]==second[k][0] for k,a in first.items()))
    for k in ("exposure","target_occupancy"):
        require(all(v==0 for v in first[k]) and any(v>0 for v in second[k]))
    changed = {k: sum(not math.isclose(x,y,rel_tol=1e-5,abs_tol=1e-12)
                      for x,y in zip(a,second[k],strict=True)) for k,a in first.items()}
    require(set(changed.values())=={420})
    return {"grid_points":len(times),"observer_count":len(first),
            "different_samples_above_fixed_numeric_floor":changed}


def evaluate(models, runtime_archive):
    raw = read_source(models)
    branches = {k: replace_input(raw,v) for k,v in (("control",b"0"),("contrast",b"200e-6"))}
    require({k:sha256(x).hexdigest() for k,x in branches.items()}==BRANCH_PINS)
    worker = Path(__file__).with_name("incretins_native_worker.py").resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="simumonde-incretins-reference-") as directory:
        root = Path(directory)
        runtime = root / "runtime"
        stage(runtime_archive,runtime)
        env = {"HOME": str(root), "LC_ALL":"C", "LD_LIBRARY_PATH":str(runtime),
               "PATH":"/no-programs-allowed"}
        for k,xml in branches.items():
            (root/f"{k}.xml").write_bytes(xml)

        def one(k):
            result = subprocess.run([sys.executable,"-B","-E","-s","-S",worker,runtime,root/f"{k}.xml"],
                                    env=env,cwd=root,capture_output=True,timeout=140,check=False)
            require(result.returncode==0 and not result.stderr and 0<len(result.stdout)<=90_001)
            return result.stdout

        with ThreadPoolExecutor(max_workers=2) as pool:
            first = list(pool.map(one,branches))
            repeat = list(pool.map(one,branches))
        require(first==repeat)
        compared = contrast(*first)
    return {
        "schema":"simumonde-osp-pinned-incretins-mechanism-reference-v1",
        "scope":"published-model-internal-numerical-comparison-only",
        "archive_sha256":ARCHIVE_SHA256,"source_sha256":SOURCE_SHA256,
        "runtime_sha256":PACKAGE_SHA256,
        "branch_trace_sha256":{k:sha256(v).hexdigest() for k,v in zip(branches,first,strict=True)},
        **compared,"fresh_native_repeat_byte_exact":True,"unchanged_source_bytes":True,
        "control_exposure_and_occupancy_zero":True,"output_contains_raw_values":False,
        "individual_records_used":False,"observed_data_validation":False,
        "clinical_validation":False,"release_authorized":False,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--operator-model-archive",required=True,type=Path)
    parser.add_argument("--operator-runtime-archive",required=True,type=Path)
    args = parser.parse_args()
    try:
        require(sys.platform=="linux")
        result = evaluate(args.operator_model_archive,args.operator_runtime_archive)
    except (OSError,ValueError,TypeError,ET.ParseError,zipfile.BadZipFile,subprocess.SubprocessError):
        parser.exit(2,"pinned-incretins-reference-refused\n")
    print(json.dumps(result,sort_keys=True,allow_nan=False))


if __name__ == "__main__":
    main()
