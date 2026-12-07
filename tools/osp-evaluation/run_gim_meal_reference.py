"""Run native stock physiology with or without one fixed oral glucose event."""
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

from gim_sealed_reference import MEAL_PIN, OBSERVERS, POINTS, SIZE, SOURCE_PIN, UNIT
from gim_sealed_reference import archive_variant, require, verify_document
from private_osp_runtime import PACKAGE_SHA256, stage
from simmodel_sealed_native import execute


def worker(runtime,path):
    with path.open("rb") as file:
        raw = file.read(SIZE+1)
    meal = sha256(raw).hexdigest()==MEAL_PIN
    observers = verify_document(raw,meal)
    return execute(runtime,path,observers,{k:UNIT for k in observers},POINTS)


def open_trace(payload):
    require(0<len(payload)<=40_000)
    x=json.loads(payload)
    require(type(x) is dict and set(x)=={"times","observed","tolerance_reduced"}
            and x["tolerance_reduced"] is False)
    times, observed = x["times"],x["observed"]
    require(type(times) is list and times==list(range(POINTS))
            and all(type(t) in (float,int) for t in times))
    require(type(observed) is dict and set(observed)==set(OBSERVERS))
    result={}
    for name,row in observed.items():
        require(type(row) is dict and set(row)=={"unit","data"} and row["unit"]==UNIT)
        seq=row["data"]
        require(type(seq) is list and len(seq)==POINTS
                and all(type(z) in (float,int) and math.isfinite(z) and z>=0 for z in seq)
                and any(z>0 for z in seq))
        result[name]=seq
    return result


def compare(control,meal):
    a,b=open_trace(control),open_trace(meal)
    require(all(a[k][0]==b[k][0] for k in a))
    diff={k:sum(not math.isclose(x,y,rel_tol=1e-5,abs_tol=1e-12)
                for x,y in zip(a[k],b[k],strict=True)) for k in a}
    require(set(diff.values())=={POINTS-1})
    signatures={k:sha256(json.dumps(values,sort_keys=True).encode()).hexdigest()
                for k,values in (("stock",a),("meal",b))}
    return {"grid_points":POINTS,"changed_above_numeric_floor":diff,
            "sequence_sha256":signatures,"matched_initial_observations":True}


def run(model,runtime_archive):
    verified=archive_variant(model)
    with tempfile.TemporaryDirectory(prefix="simumonde-gim-reference-") as directory:
        root=Path(directory)
        runtime=root/"runtime"
        stage(runtime_archive,runtime)
        files=[]
        for name,data in zip(("stock","meal"),verified,strict=True):
            path=root/f"{name}.xml"
            path.write_bytes(data)
            files.append(path)
        env={"HOME":str(root),"LC_ALL":"C","LD_LIBRARY_PATH":str(runtime),"PATH":"/no-programs-allowed"}
        source=Path(__file__).resolve(strict=True)
        def one(path):
            result=subprocess.run([sys.executable,"-B","-E","-s","-S",source,"--private-worker",runtime,path],
                                  cwd=root,env=env,capture_output=True,check=False,timeout=120)
            require(result.returncode==0 and not result.stderr and 0<len(result.stdout)<=40_000)
            return result.stdout
        with ThreadPoolExecutor(max_workers=2) as pool:
            first=list(pool.map(one,files))
            second=list(pool.map(one,files))
        require(first==second)
        result=compare(*first)
    return {
        "schema":"simumonde-gim-native-meal-reference-v1",
        "scope":"published-whole-body-model-stock-state-numerical-comparison",
        "source_sha256":SOURCE_PIN,"derived_meal_sha256":MEAL_PIN,"runtime_sha256":PACKAGE_SHA256,
        "changed_input_flags":1,"comparison":result,"repeat_exact_in_fresh_processes":True,
        "uses_authored_study_steady_state":False,"observed_data_comparison":False,
        "clinical_validation":False,"release_authorized":False,"raw_trajectories_published":False,
    }


def main():
    if len(sys.argv)==4 and sys.argv[1]=="--private-worker":
        try:
            result=worker(Path(sys.argv[2]),Path(sys.argv[3]))
            payload=json.dumps(result,allow_nan=False).encode("ascii")
            require(len(payload)<=39_999)
            sys.stdout.buffer.write(payload+b"\n")
        except (OSError,ValueError,TypeError,KeyError,ET.ParseError):
            raise SystemExit(2)
        return
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--operator-model-reference",required=True,type=Path)
    parser.add_argument("--operator-runtime-archive",required=True,type=Path)
    args=parser.parse_args()
    try:
        require(sys.platform=="linux")
        result=run(args.operator_model_reference,args.operator_runtime_archive)
    except (OSError,ValueError,TypeError,KeyError,ET.ParseError,subprocess.SubprocessError):
        parser.exit(2,"pinned-gim-meal-reference-refused\n")
    print(json.dumps(result,sort_keys=True,allow_nan=False))


if __name__=="__main__":
    main()
