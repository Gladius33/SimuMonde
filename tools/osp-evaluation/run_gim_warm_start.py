"""Rebase the approved closed control after warmup and keep only a numerical receipt."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET

from gim_sealed_reference import OBSERVERS, POINTS, SIZE, SOURCE_PIN, UNIT, require
from gim_warm_state import NATIVE_END, TOLERANCE, WARM, compare, instrument, parse, seed, state_digest
from private_osp_runtime import PACKAGE_SHA256, stage, verified_file
from simmodel_sealed_native import execute


def warm(runtime,root):
    source=root/"stock.xml"
    with verified_file(source,SIZE,SOURCE_PIN) as f:
        stock=f.read(SIZE+1)
    plan=parse(stock)
    extended=root/"instrumented.xml"
    extended.write_bytes(instrument(plan))
    units=dict.fromkeys(OBSERVERS,UNIT)
    continuous = execute(runtime,extended,OBSERVERS,units,NATIVE_END+1,
                         capture_ids=tuple(sorted(plan.literal)),capture_tick=WARM)
    require(continuous["times"]==list(range(NATIVE_END+1)))
    states=continuous["native_state"]
    derived=seed(plan,states)
    resume_path=root/"reseeded.xml"
    resume_path.write_bytes(derived)
    resumed=execute(runtime,resume_path,OBSERVERS,units,POINTS)
    unchanged=execute(runtime,source,OBSERVERS,units,POINTS)
    require(resumed["times"]==unchanged["times"]==list(range(POINTS)))
    checks={k:compare(continuous["observed"][k]["data"],resumed["observed"][k]["data"],
                       unchanged["observed"][k]["data"]) for k in OBSERVERS}
    return {
        "schema":"simumonde-gim-numerical-warm-start-v1",
        "scope":"closed-stock-model-selected-readouts-only",
        "source_sha256":SOURCE_PIN,"runtime_sha256":PACKAGE_SHA256,
        "state_sha256":state_digest(states),"derived_model_sha256":sha256(derived).hexdigest(),
        "native_warm_model_minute":WARM,"relative_observer_error_tolerance":TOLERANCE,
        "literal_states_written":len(states),"formula_states_not_written":len(plan.formulas),
        "compact_constants":continuous["compact_constants"],
        "signed_internal_states_written_without_clipping":sum(x<0 for x in states.values()),
        "comparison":checks,"all_observers_in_band":all(x["in_band"] for x in checks.values()),
        "supplied_subject_data_used":False,"authored_steady_state_parameters_applied":False,
        "observed_data_comparison":False,"physiological_state_admissibility_verified":False,
        "raw_state_disclosed":False,"clinical_validation":False,
        "full_solver_continuation_claimed":False,"release_authorized":False,
    }


def run(model,runtime_archive):
    with verified_file(model,SIZE,SOURCE_PIN) as f:
        raw=f.read(SIZE+1)
    worker=Path(__file__).resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="simumonde-gim-warm-") as directory:
        root=Path(directory)
        runtime=root/"runtime"
        stage(runtime_archive,runtime)
        env={"HOME":str(root),"LC_ALL":"C","LD_LIBRARY_PATH":str(runtime),"PATH":"/no-programs-allowed"}
        previous=None
        for n in range(2):
            work=root/str(n)
            work.mkdir(mode=0o700)
            (work/"stock.xml").write_bytes(raw)
            result=subprocess.run([sys.executable,"-B","-E","-s","-S",worker,"--private-worker",runtime,work],
                                  env=env,cwd=work,capture_output=True,check=False,timeout=140)
            require(result.returncode==0 and not result.stderr and 0<len(result.stdout)<=4096)
            require(previous is None or previous==result.stdout)
            previous=result.stdout
    return {**json.loads(previous),"repeat_exact_in_fresh_processes":True}


def main():
    if len(sys.argv)==4 and sys.argv[1]=="--private-worker":
        try:
            print(json.dumps(warm(Path(sys.argv[2]),Path(sys.argv[3])),sort_keys=True,allow_nan=False))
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
        parser.exit(2,"pinned-gim-warm-start-refused\n")
    print(json.dumps(result,sort_keys=True,allow_nan=False))


if __name__=="__main__":
    main()
