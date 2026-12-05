#!/usr/bin/env python3
"""Measure a private zero-time handoff; never enable reuse or write snapshot bytes."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import runpy
import subprocess
from tempfile import TemporaryDirectory
from time import perf_counter_ns

from cardio_renal_restore_audit import LIMIT, Case, measure_fresh
from native_snapshot_binding import MAX_BYTES, SnapshotBinding
from study_inputs import digest, require, snapshot_data

helper = runpy.run_path(str(Path(__file__).with_name("verify-cardio-renal-restore.py")))
CASES, MANIFEST, stage, run = (helper[name] for name in ("CASES", "MANIFEST", "stage", "run"))


def audit(probe, probe_sha, data, root, profile, coeff, window, grid, _):
    def timed(mode, payload=None):
        start = perf_counter_ns()
        raw = run([probe, mode, *argv], root, payload, LIMIT)
        return raw, perf_counter_ns() - start

    argv = [data, *profile, *coeff, *window, *grid]
    case = Case(tuple(map(float, coeff)), int(window[0]), int(window[1]),
                float(window[2]), tuple(map(int, grid)))
    request = "\n".join(("initial-v1", *profile, *coeff, *window, *grid, "")).encode("ascii")
    with ThreadPoolExecutor(max_workers=2) as pool:
        baseline = pool.submit(timed, "--cardio-renal-pulmonary")
        start = perf_counter_ns()
        env = {"PATH": os.defpath, "LC_ALL": "C", "HOME": str(root), "TMPDIR": str(root)}
        capture = subprocess.run([probe, "--cardio-renal-initial-capture-worker", *argv],
                                 cwd=root, env=env, stdin=subprocess.DEVNULL,
                                 capture_output=True, timeout=420, check=True)
        capture_ns = perf_counter_ns() - start
        snap = capture.stdout
        require(not capture.stderr and 0 < len(snap) <= MAX_BYTES,
                "capture did not return one bounded binary snapshot")
        bound = SnapshotBinding.seal(snap, probe_sha, MANIFEST, request)
        body, resume_ns = timed("--cardio-renal-initial-resume-worker",
                                bound.private_bytes(probe_sha, MANIFEST, request))
        reference, baseline_ns = baseline.result()
    result = measure_fresh(reference, body, case, 0, len(snap), initial=True)
    require(min(baseline_ns, capture_ns, resume_ns) > 0, "missing measured time")
    empty = subprocess.run([probe, "--cardio-renal-initial-resume-worker", *argv],
                           cwd=root, input=b"", capture_output=True, timeout=15, check=False)
    require(empty.returncode == 7 and not empty.stdout, "empty initial snapshot was not refused")
    return {"input_sha256": digest(request), "baseline_sha256": digest(reference),
            "restored_trace_sha256": digest(body), "empty_snapshot_refused": True,
            "baseline_wall_ns": baseline_ns, "capture_wall_ns": capture_ns,
            "resume_wall_ns": resume_ns, **result}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--probe", type=Path, required=True)
    parser.add_argument("--probe-sha256", required=True)
    parser.add_argument("--data", type=Path, required=True)
    args = parser.parse_args()
    with TemporaryDirectory(prefix="simumonde-cardiorenal-initial-") as work:
        root = Path(work)
        probe = stage(args.probe, root / "probe", args.probe_sha256)
        data = root / "assets"
        actual, _ = snapshot_data(args.data, data)
        require(actual == MANIFEST, "native asset identity was not verified")
        cases = [audit(probe, args.probe_sha256, data, root, *case) for case in CASES]
    print(json.dumps({"scope": "fictional-initial-state-sampled-probe",
                      "probe_sha256": args.probe_sha256, "manifest_sha256": actual,
                      "concurrent_wall_times_not_benchmark": True,
                      "reuse_enabled": False, "snapshot_bytes_distributed": False,
                      "checkpoint_equivalence_claimed": False, "clinical_validation": False,
                      "cases": cases}, sort_keys=True))


if __name__ == "__main__":
    main()
