"""Run only the pinned author virtual example; emit a numerical receipt, not traces."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET

from gim_author_ogtt import SCENARIO_END, SETTLING_END, followup, prepare
from gim_author_table import TABLE_SHA256
from gim_protocol_provenance import AUTHOR_SCRIPT_PIN
from gim_sealed_reference import OBSERVERS, SOURCE_PIN, UNIT, require
from gim_warm_state import state_digest
from private_osp_runtime import PACKAGE_SHA256, stage
from simmodel_sealed_native import execute

READOUTS = {label: OBSERVERS[label] for label in ("glucose", "insulin")}


def worker(runtime, root, sources):
    plan, settling, table = prepare(*sources)
    first, second = root / "settling.xml", root / "followup.xml"
    first.write_bytes(settling)
    unit = dict.fromkeys(READOUTS, UNIT)
    start = execute(runtime, first, READOUTS, unit, SETTLING_END + 1,
                    capture_ids=tuple(sorted(plan.literal)), capture_tick=SETTLING_END)
    require(start["times"] == list(range(SETTLING_END + 1)))
    states = start["native_state"]
    raw = followup(plan, states)
    second.write_bytes(raw)
    end = execute(runtime, second, READOUTS, unit, SCENARIO_END + 1)
    require(end["times"] == list(range(SCENARIO_END + 1)))
    checks = {}
    for label in READOUTS:
        values = end["observed"][label]["data"]
        require(len(values) == SCENARIO_END + 1 and len(set(values)) > 1)
        checks[label] = sha256(b"".join(struct.pack("<d", v) for v in values)).hexdigest()
    return {
        "schema": "simumonde-gim-author-ogtt-virtual-numerical-v1",
        "scope": "pinned-virtual-author-procedure-numerical-reexecution-only",
        "source_sha256": SOURCE_PIN, "workbook_sha256": TABLE_SHA256,
        "script_sha256": AUTHOR_SCRIPT_PIN, "runtime_sha256": PACKAGE_SHA256,
        "state_sha256": state_digest(states), "derived_sha256": sha256(raw).hexdigest(),
        "settling_points": len(start["times"]), "followup_points": len(end["times"]),
        "literal_states_written": len(states), "formula_states_not_written": len(plan.formulas),
        "followup_trace_sha256": checks, "workbook_profile": table,
        "patient_data_used": False, "author_matlab_runtime_equivalence": False,
        "physiological_validation": False, "clinical_validation": False,
        "native_solver_state_restored": False, "release_authorized": False,
    }


def run(sources, archive):
    require(sys.platform == "linux")
    paths = [p.resolve(strict=True) for p in sources]
    with tempfile.TemporaryDirectory(prefix="simumonde-gim-author-ogtt-") as tmp:
        root = Path(tmp)
        runtime = root / "runtime"
        stage(archive, runtime)
        previous = None
        for seq in range(2):
            work = root / str(seq)
            work.mkdir(mode=0o700)
            proc = subprocess.run(
                [sys.executable, "-B", "-E", "-s", Path(__file__).resolve(), "--private-worker",
                 runtime, work, *paths],
                cwd=work, env={"HOME": str(root), "LC_ALL": "C", "LD_LIBRARY_PATH": str(runtime),
                               "PATH": "/no-programs-allowed"}, capture_output=True, timeout=160,
            )
            require(proc.returncode == 0 and not proc.stderr and 0 < len(proc.stdout) <= 8192)
            require(previous is None or proc.stdout == previous)
            previous = proc.stdout
    return {**json.loads(previous), "repeat_exact_in_fresh_processes": True}


def main():
    if len(sys.argv) == 7 and sys.argv[1] == "--private-worker":
        try:
            print(json.dumps(worker(Path(sys.argv[2]), Path(sys.argv[3]), list(map(Path, sys.argv[4:]))),
                             sort_keys=True, allow_nan=False))
        except (OSError, ImportError, ValueError, TypeError, KeyError, ET.ParseError):
            raise SystemExit(2)
        return
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("model-reference", "parameter-table", "author-script", "runtime-archive"):
        parser.add_argument("--operator-" + name, required=True, type=Path)
    a = parser.parse_args()
    try:
        result = run([a.operator_model_reference, a.operator_parameter_table, a.operator_author_script],
                     a.operator_runtime_archive)
    except (OSError, ImportError, ValueError, TypeError, KeyError, ET.ParseError, subprocess.SubprocessError):
        parser.exit(2, "pinned-gim-author-ogtt-refused\n")
    print(json.dumps(result, sort_keys=True, allow_nan=False))


if __name__ == "__main__":
    main()
