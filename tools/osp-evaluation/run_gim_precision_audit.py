"""Numerical sensitivity of fixed-model restart; does not change stock policy."""
import argparse
import json
import math
from pathlib import Path
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET

from gim_meal_rebase import compare_four, paired
from gim_precision_profiles import MODES, precision
from gim_sealed_reference import OBSERVERS, POINTS, SIZE, SOURCE_PIN, UNIT, require
from gim_warm_state import FLOOR, NATIVE_END, TOLERANCE, WARM, instrument, parse, state_digest
from private_osp_runtime import PACKAGE_SHA256, stage, verified_file
from simmodel_sealed_native import execute


def more_precise_consistency(a,b):
    require(set(a)==set(b)=={"continuous-meal","warm-meal"})
    verdict={}
    for role in a:
        require(set(a[role])==set(b[role])==set(OBSERVERS))
        out={}
        for name in OBSERVERS:
            m,n=a[role][name],b[role][name]
            require(len(m)==len(n)==POINTS and
                    all(type(x) in (float,int) and math.isfinite(x) and x>=0 for x in (*m,*n)))
            out[name]=max(abs(x-y)/max(abs(x),abs(y),FLOOR) for x,y in zip(m,n,strict=True))
        verdict[role]=out
    return verdict


def band_decision(cases,cross):
    require(set(cases)==set(MODES) and set(cross)=={"continuous-meal","warm-meal"})
    require(all(set(v)==set(OBSERVERS) and
                all(type(x) in (float,int) and math.isfinite(x) and x>=0 for x in v.values())
                for v in cross.values()))
    status={k:v["numerical_meal_restart_comparison_passed"] for k,v in cases.items()}
    require(all(type(x) is bool for x in status.values()))
    return (not status["published"] and status["diagnostic-100x"] and status["diagnostic-1000x"]
            and max(max(r.values()) for r in cross.values())<=TOLERANCE)


def audit(rt,root):
    with verified_file(root/"stock.xml",SIZE,SOURCE_PIN) as f:
        plan=parse(f.read(SIZE+1))
    units=dict.fromkeys(OBSERVERS,UNIT)
    result, traces={},{}
    for mode in MODES:
        def simulate(name,raw,n,**capture):
            adjusted,tolerances=precision(raw,mode)
            file=root/f"{mode}-{name}.xml"
            file.write_bytes(adjusted)
            out=execute(rt,file,OBSERVERS,units,n,expected_tolerances=tolerances,**capture)
            require(out["times"]==list(range(n)))
            return {k:v["data"] for k,v in out["observed"].items()},out.get("native_state")

        a,states=simulate("warm-capture",instrument(plan),NATIVE_END+1,
                          capture_ids=tuple(sorted(plan.literal)),capture_tick=WARM)
        variants=paired(plan,states)
        c,_=simulate("continued-control",variants.continuous_reference,NATIVE_END+1)
        b,_=simulate("continued-meal",variants.continuous_event,NATIVE_END+1)
        d,_=simulate("restarted-control",variants.warm_reference,POINTS)
        m,_=simulate("restarted-meal",variants.warm_event,POINTS)
        require(a==c)
        cases=compare_four(c,b,d,m)
        result[mode]={**cases,
                      "solver_absolute_tolerance":float(MODES[mode][0]),
                      "solver_relative_tolerance":float(MODES[mode][1]),
                      "literal_state_sha256":state_digest(states),
                      "native_tolerances_confirmed":True,
                      "signed_internal_count_not_clipped":sum(x<0 for x in states.values())}
        if mode!="published":
            traces[mode]={"continuous-meal":{k:x[WARM:] for k,x in b.items()},
                          "warm-meal":m}
    agreement=more_precise_consistency(traces["diagnostic-100x"],traces["diagnostic-1000x"])
    return {
        "schema":"simumonde-gim-meal-solver-precision-audit-v1","source_sha256":SOURCE_PIN,
        "runtime_sha256":PACKAGE_SHA256,
        "scope":"private-model-solver-sensitivity-only",
        "profiles":result,"cross_precision_max_fractional_discrepancy":agreement,
        "fixed_diagnostic_band_confirmed":band_decision(result,agreement),
        "stock_policy_changed":False,"physiology_parameters_edited":False,
        "clinical_validation":False,"observed_data_comparison":False,
        "full_solver_continuation_claimed":False,"raw_model_states_or_trajectories_published":False,
        "release_authorized":False,
    }


def run(model,runtime_archive):
    with verified_file(model,SIZE,SOURCE_PIN) as f:
        raw=f.read(SIZE+1)
    worker=Path(__file__).resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="simumonde-gim-precision-") as directory:
        root=Path(directory)
        rt=root/"runtime"
        stage(runtime_archive,rt)
        env={"HOME":str(root),"LC_ALL":"C","LD_LIBRARY_PATH":str(rt),"PATH":"/no-programs-allowed"}
        previous=None
        for seq in range(2):
            work=root/str(seq)
            work.mkdir(mode=0o700)
            (work/"stock.xml").write_bytes(raw)
            proc=subprocess.run([sys.executable,"-B","-E","-s","-S",worker,"--private-worker",rt,work],
                                env=env,cwd=work,capture_output=True,timeout=200,check=False)
            require(proc.returncode==0 and not proc.stderr and 0<len(proc.stdout)<=16_384)
            require(previous is None or previous==proc.stdout)
            previous=proc.stdout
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
    args=parser.parse_args()
    try:
        require(sys.platform=="linux")
        result=run(args.operator_model_reference,args.operator_runtime_archive)
    except (OSError,ValueError,TypeError,KeyError,ET.ParseError,subprocess.SubprocessError):
        parser.exit(2,"pinned-gim-solver-precision-audit-refused\n")
    print(json.dumps(result,sort_keys=True,allow_nan=False))


if __name__=="__main__":
    main()
