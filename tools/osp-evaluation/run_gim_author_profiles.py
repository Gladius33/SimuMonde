"""Execute the two explicit published virtual profile tables without interventions."""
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

from gim_author_table import OVERLAY_PINS, TABLE_SHA256, overlay
from gim_sealed_reference import OBSERVERS,POINTS,SIZE,SOURCE_PIN,UNIT,require
from private_osp_runtime import PACKAGE_SHA256,stage,verified_file
from run_gim_meal_reference import open_trace
from simmodel_sealed_native import execute


def worker(rt,model):
    with model.open("rb") as f:
        raw=f.read(SIZE+1024)
    require(0<len(raw)<SIZE+1024 and sha256(raw).hexdigest() in (SOURCE_PIN,*OVERLAY_PINS.values()))
    tree=ET.fromstring(raw)
    flags=[p for p in tree.findall("{*}ParameterList/{*}P")
           if p.get("path","").endswith("|ProtocolSchemaItem|Active")]
    require(len(flags)==17 and all(p.get("formulaId") is None and p.get("value")=="0" for p in flags))
    return execute(rt,model,OBSERVERS,dict.fromkeys(OBSERVERS,UNIT),POINTS)


def summarize(traces):
    require(set(traces)=={"stock",*OVERLAY_PINS})
    verified={k:open_trace(raw) for k,raw in traces.items()}
    reference=verified["stock"]
    branches={}
    for k,out in verified.items():
        differences={name: sum(not math.isclose(x,y,rel_tol=1e-5,abs_tol=1e-12)
                               for x,y in zip(values,reference[name],strict=True))
                     for name,values in out.items()}
        branches[k]={"trace_sha256":sha256(json.dumps(out,sort_keys=True).encode()).hexdigest(),
                     "changed_above_numeric_floor_vs_unclassified_stock":differences}
    return branches


def run(model,parameter_table,runtime_archive):
    with verified_file(model,SIZE,SOURCE_PIN) as f:
        stock=f.read(SIZE+1)
    profiles={"stock":stock}
    verified={}
    for profile in OVERLAY_PINS:
        profiles[profile],verified[profile]=overlay(stock,parameter_table,profile)
    program=Path(__file__).resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="simumonde-gim-author-profile-") as directory:
        root=Path(directory)
        rt=root/"runtime"
        stage(runtime_archive,rt)
        env={"HOME":str(root),"LC_ALL":"C","LD_LIBRARY_PATH":str(rt),"PATH":"/no-programs-allowed"}
        for k,xml in profiles.items():
            (root/f"{k}.xml").write_bytes(xml)

        def one(key):
            output=subprocess.run([sys.executable,"-B","-E","-s","-S",program,"--private-worker",rt,root/f"{key}.xml"],
                                  env=env,cwd=root,capture_output=True,timeout=140,check=False)
            require(output.returncode==0 and not output.stderr and 0<len(output.stdout)<=40_000)
            return output.stdout
        with ThreadPoolExecutor(max_workers=3) as pool:
            first=dict(zip(profiles,pool.map(one,profiles),strict=True))
            repeat=dict(zip(profiles,pool.map(one,profiles),strict=True))
        require(first==repeat)
        compared=summarize(first)
    return {
        "schema":"simumonde-gim-native-author-tables-v1",
        "scope":"author-parameter-tables-virtual-closed-model-only",
        "parameter_workbook_sha256":TABLE_SHA256,"model_source_sha256":SOURCE_PIN,"runtime_sha256":PACKAGE_SHA256,
        "parameter_overlays":verified,"observers":compared,"grid_points":POINTS,
        "stock_type_selector_unclassified":2,"all_model_intervention_flags_disabled":True,
        "parameter_units_converted":False,"repeat_exact_in_fresh_processes":True,
        "individual_data_used":False,"observed_data_comparison":False,"raw_curves_disclosed":False,
        "clinical_validation":False,"release_authorized":False,
    }


def main():
    if len(sys.argv)==4 and sys.argv[1]=="--private-worker":
        try:
            print(json.dumps(worker(Path(sys.argv[2]),Path(sys.argv[3])),sort_keys=True,allow_nan=False))
        except (OSError,ValueError,TypeError,KeyError,ET.ParseError):
            raise SystemExit(2)
        return
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--operator-model-reference",required=True,type=Path)
    parser.add_argument("--operator-parameter-table",required=True,type=Path)
    parser.add_argument("--operator-runtime-archive",required=True,type=Path)
    args=parser.parse_args()
    try:
        require(sys.platform=="linux")
        result=run(args.operator_model_reference,args.operator_parameter_table,args.operator_runtime_archive)
    except (OSError,ImportError,ValueError,TypeError,KeyError,ET.ParseError,subprocess.SubprocessError):
        parser.exit(2,"pinned-gim-author-table-refused\n")
    print(json.dumps(result,sort_keys=True,allow_nan=False))


if __name__=="__main__":
    main()
