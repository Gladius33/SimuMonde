"""Run only the pinned author virtual example; emit a numerical receipt, not traces."""
import argparse
from hashlib import sha256
import json
import math
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET

from gim_author_ogtt import SCENARIO_END, SETTLING_END, followup, paired_followup, prepare
from gim_author_table import TABLE_SHA256, workbook_reader_probe
from gim_pair_summary import integrated_delta_area, paired_deltas, sampled_delta_bounds
from gim_protocol_provenance import AUTHOR_SCRIPT_PIN
from gim_sealed_reference import OBSERVERS, SOURCE_PIN, UNIT, require
from gim_warm_state import state_digest
from private_osp_runtime import PACKAGE_SHA256, stage
from simmodel_sealed_native import execute

READOUTS = {label: OBSERVERS[label] for label in ("glucose", "insulin")}


def contrast(control, authored):
    require(set(control) == set(authored) == set(READOUTS))
    result = {}
    for label in READOUTS:
        left, right = control[label], authored[label]
        require(len(left) == len(right) == SCENARIO_END + 1 and
                all(type(v) in (float, int) and math.isfinite(v) and v >= 0 for v in (*left, *right)))
        def same(a, b):
            return abs(a - b) <= 1e-12 + 1e-9 * max(abs(a), abs(b))
        require(same(left[0], right[0]))
        changed = sum(not same(a, b) for a, b in zip(left[1:], right[1:], strict=True))
        require(changed > 0)
        result[label] = {"samples_with_numeric_difference": changed, "origin_matched": True,
                         "control_sha256": sha256(b"".join(struct.pack("<d", v) for v in left)).hexdigest()}
    return result


def quantify(control, event):
    require(set(control) == set(event) == set(READOUTS))
    readouts = {}
    for label in READOUTS:
        values = paired_deltas(control[label], event[label], SCENARIO_END + 1)
        readouts[label] = {**sampled_delta_bounds(values),
                           "linear_grid_area": integrated_delta_area(values)}
    return {"sign": "authored-minus-matched-no-input",
            "time_unit": "minute", "sample_unit": "umol/L",
            "area_unit": "umol*minute/L", "readouts": readouts}


def worker(runtime, root, sources, paired=False, summary=False):
    require(not summary or paired)
    plan, settling, table = prepare(*sources)
    first, second = root / "settling.xml", root / "followup.xml"
    first.write_bytes(settling)
    unit = dict.fromkeys(READOUTS, UNIT)
    start = execute(runtime, first, READOUTS, unit, SETTLING_END + 1,
                    capture_ids=tuple(sorted(plan.literal)), capture_tick=SETTLING_END)
    require(start["times"] == list(range(SETTLING_END + 1)))
    states = start["native_state"]
    control_raw, raw = paired_followup(plan, states) if paired else (None, followup(plan, states))
    second.write_bytes(raw)
    end = execute(runtime, second, READOUTS, unit, SCENARIO_END + 1)
    require(end["times"] == list(range(SCENARIO_END + 1)))
    checks = {}
    for label in READOUTS:
        values = end["observed"][label]["data"]
        require(len(values) == SCENARIO_END + 1 and len(set(values)) > 1)
        checks[label] = sha256(b"".join(struct.pack("<d", v) for v in values)).hexdigest()
    result = {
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
    if paired:
        quiet = root / "matched-no-input.xml"
        quiet.write_bytes(control_raw)
        baseline = execute(runtime, quiet, READOUTS, unit, SCENARIO_END + 1)
        require(baseline["times"] == end["times"])
        def extract(x):
            return {k: v["data"] for k, v in x["observed"].items()}
        result.update(
            schema="simumonde-gim-author-ogtt-virtual-paired-v1",
            scope="mathematical-effect-of-two-switches-in-pinned-virtual-model-only",
            paired_contrast=contrast(extract(baseline), extract(end)),
            matched_seed=True, disabled_in_control=["oral-input", "gastric-event"],
            efficacy_estimated=False, observation_data_compared=False,
        )
        if summary:
            result["schema"] = "simumonde-gim-author-ogtt-virtual-paired-summary-v1"
            result["numerical_summary"] = quantify(extract(baseline), extract(end))
    return result


def run(sources, archive, paired=False, summary=False):
    require(not summary or paired)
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
                 runtime, work, *paths,
                 *(["--summary"] if summary else ["--paired"] if paired else [])],
                cwd=work, env={"HOME": str(root), "LC_ALL": "C", "LD_LIBRARY_PATH": str(runtime),
                               "PATH": "/no-programs-allowed"}, capture_output=True, timeout=160,
            )
            require(proc.returncode == 0 and not proc.stderr and 0 < len(proc.stdout) <= 8192)
            require(previous is None or proc.stdout == previous)
            previous = proc.stdout
    return {**json.loads(previous), "repeat_exact_in_fresh_processes": True}


PAIR_RECEIPT_PIN = "af4b32922dca18e573008b05329fa2d1c9de8303a38a0dd35b9532b16273c0f8"


def paired_proof_wire(receipt):
    raw = json.dumps(receipt, sort_keys=True, allow_nan=False).encode("ascii") + b"\n"
    actual = sha256(raw).hexdigest()
    require(actual == PAIR_RECEIPT_PIN)
    # Pin all provenance, grids, statuses and observation hashes before
    # reducing the private result to this bounded numeric reference receipt.
    return ("simumonde-gim-author-paired-proof-v1\n"
            f"private-receipt-sha256\t{actual}\n"
            "grids\t1001\t351\tminute\n"
            "matched-origin\tglucose\tinsulin\n"
            "complete\tvirtual-numerical-reference-only\tno-clinical-inference\n")


def main():
    if sys.argv[1:] == ["--workbook-reader-check"]:
        workbook_reader_probe()
        return
    if sys.argv[1:2] == ["--private-worker"]:
        args = sys.argv[2:]
        summary = len(args) == 6 and args[-1] == "--summary"
        paired = summary or (len(args) == 6 and args[-1] == "--paired")
        if len(args) != (6 if paired else 5):
            raise SystemExit(2)
        try:
            print(json.dumps(worker(Path(args[0]), Path(args[1]), list(map(Path, args[2:5])), paired, summary),
                             sort_keys=True, allow_nan=False))
        except (OSError, ImportError, ValueError, TypeError, KeyError, ET.ParseError):
            raise SystemExit(2)
        return
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("model-reference", "parameter-table", "author-script", "runtime-archive"):
        parser.add_argument("--operator-" + name, required=True, type=Path)
    options = parser.add_mutually_exclusive_group()
    options.add_argument("--paired-reference", action="store_true", help="compare two fixed model arms")
    options.add_argument("--paired-proof-wire", action="store_true", help="emit the sealed paired proof only")
    options.add_argument("--paired-numerical-summary", action="store_true",
                         help="emit signed numerical contrasts for the fixed virtual arms locally")
    a = parser.parse_args()
    try:
        result = run([a.operator_model_reference, a.operator_parameter_table, a.operator_author_script],
                     a.operator_runtime_archive,
                     a.paired_reference or a.paired_proof_wire or a.paired_numerical_summary,
                     summary=a.paired_numerical_summary)
        output = paired_proof_wire(result) if a.paired_proof_wire else json.dumps(
            result, sort_keys=True, allow_nan=False) + "\n"
    except (OSError, ImportError, ValueError, TypeError, KeyError, ET.ParseError, subprocess.SubprocessError):
        parser.exit(2, "pinned-gim-author-ogtt-refused\n")
    sys.stdout.write(output)


if __name__ == "__main__":
    main()
