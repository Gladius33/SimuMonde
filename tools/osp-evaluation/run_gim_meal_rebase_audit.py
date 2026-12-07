"""Audit whether the same stock meal is invariant to a numerical warm restart."""
import argparse
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET

from gim_meal_rebase import compare_four, paired
from gim_sealed_reference import OBSERVERS, POINTS, SIZE, SOURCE_PIN, UNIT, require
from gim_warm_state import NATIVE_END, WARM, instrument, parse, state_digest
from private_osp_runtime import PACKAGE_SHA256, stage, verified_file
from simmodel_sealed_native import execute


def audit(runtime, root):
    with verified_file(root/"stock.xml",SIZE,SOURCE_PIN) as f:
        plan=parse(f.read(SIZE+1))
    units=dict.fromkeys(OBSERVERS,UNIT)

    def simulate(name,raw,n,**capture):
        p=root/f"{name}.xml"
        p.write_bytes(raw)
        out=execute(runtime,p,OBSERVERS,units,n,**capture)
        require(out["times"]==list(range(n)))
        return ({k:row["data"] for k,row in out["observed"].items()},out.get("native_state"))

    first,states=simulate("warm-capture",instrument(plan),NATIVE_END+1,
                          capture_ids=tuple(sorted(plan.literal)),capture_tick=WARM)
    variants=paired(plan,states)
    continuous,_=simulate("continued-control",variants.continuous_reference,NATIVE_END+1)
    treated,_=simulate("continued-meal",variants.continuous_event,NATIVE_END+1)
    warm,_=simulate("restarted-control",variants.warm_reference,POINTS)
    meal,_=simulate("restarted-meal",variants.warm_event,POINTS)
    require(first==continuous)
    result=compare_four(continuous,treated,warm,meal)
    return {
        "schema":"simumonde-gim-warm-event-rebase-audit-v1",
        "scope":"closed-stock-model-stock-meal-numerical-audit-only",
        "archive_source_sha256":SOURCE_PIN,"runtime_sha256":PACKAGE_SHA256,
        "state_sha256":state_digest(states),"capture_output_instrumentation_unbiased":True,
        "event_identity":"source-oral-glucose-event-only",
        "continuous_start_model_minute":WARM,"relative_restart_model_minute":0,
        "literal_states_written":len(states),"formula_states_not_written":len(plan.formulas),
        "raw_state_disclosed":False,"raw_observations_disclosed":False,
        "observed_data_comparison":False,"clinical_validation":False,
        "full_solver_continuation_claimed":False,"release_authorized":False,**result,
    }


def run(model,runtime_archive):
    with verified_file(model,SIZE,SOURCE_PIN) as f:
        raw=f.read(SIZE+1)
    worker=Path(__file__).resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="simumonde-gim-event-audit-") as directory:
        root=Path(directory)
        rt=root/"runtime"
        stage(runtime_archive,rt)
        env={"HOME":str(root),"LC_ALL":"C","LD_LIBRARY_PATH":str(rt),"PATH":"/no-programs-allowed"}
        previous=None
        for seq in range(2):
            work=root/str(seq)
            work.mkdir(mode=0o700)
            (work/"stock.xml").write_bytes(raw)
            result=subprocess.run([sys.executable,"-B","-E","-s","-S",worker,"--private-worker",rt,work],
                                  env=env,cwd=work,capture_output=True,timeout=160,check=False)
            require(result.returncode==0 and not result.stderr and 0<len(result.stdout)<=6144)
            require(previous is None or previous==result.stdout)
            previous=result.stdout
    return {**json.loads(previous),"repeat_exact_in_fresh_processes":True}


def main():
    if len(sys.argv)==4 and sys.argv[1]=="--private-worker":
        try:
            print(json.dumps(audit(Path(sys.argv[2]),Path(sys.argv[3])),sort_keys=True,allow_nan=False))
        except (OSError,ValueError,TypeError,KeyError,ET.ParseError):
            raise SystemExit(2)
        return
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--operator-model-reference",required=True,type=Path)
    parser.add_argument("--operator-runtime-archive",required=True,type=Path)
    parser.add_argument("--require-agreement",action="store_true")
    args=parser.parse_args()
    try:
        require(sys.platform=="linux")
        result=run(args.operator_model_reference,args.operator_runtime_archive)
    except (OSError,ValueError,TypeError,KeyError,ET.ParseError,subprocess.SubprocessError):
        parser.exit(2,"pinned-gim-warm-meal-audit-refused\n")
    print(json.dumps(result,sort_keys=True,allow_nan=False))
    if args.require_agreement and not result["numerical_meal_restart_comparison_passed"]:
        raise SystemExit(3)


if __name__=="__main__":
    main()
