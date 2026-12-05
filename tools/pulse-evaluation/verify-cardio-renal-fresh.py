#!/usr/bin/env python3
"""Transfer snapshots between isolated local children; never write the bytes to disk."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import runpy
import subprocess
from tempfile import TemporaryDirectory

from cardio_renal_restore_audit import LIMIT, Case, measure_fresh
from native_snapshot_binding import MAX_BYTES, SnapshotBinding
from study_inputs import digest, require, snapshot_data

helper = runpy.run_path(str(Path(__file__).with_name("verify-cardio-renal-restore.py")))
CASES, MANIFEST, stage, run = (helper[name] for name in ("CASES", "MANIFEST", "stage", "run"))


def identity(profile, coefficients, window, grid, cut):
    return "\n".join(("\t".join(profile), "\t".join(coefficients), "\t".join(window),
                       "\t".join(grid), cut, "")).encode("ascii")


def local_capture(probe, argv, root):
    env = {"PATH": os.defpath, "LC_ALL": "C", "HOME": str(root), "TMPDIR": str(root)}
    result = subprocess.run([probe, "--cardio-renal-capture-worker", *argv],
                            cwd=root, env=env, stdin=subprocess.DEVNULL,
                            capture_output=True, timeout=420, check=True)
    require(not result.stderr and 0 < len(result.stdout) <= MAX_BYTES,
            "capture did not return one bounded snapshot")
    return result.stdout


def audit(probe, provenance, data, root, profile, coeff, window, grid, cuts):
    onset, withdrawal = map(int, window[:2])
    plan = Case(tuple(map(float, coeff)), onset, withdrawal, float(window[2]), tuple(map(int, grid)))
    args = [data, *profile, *coeff, *window]
    reference = run([probe, "--cardio-renal-pulmonary", *args, *grid], root, limit=LIMIT)

    def transfer(cut):
        request = identity(profile, coeff, window, grid, cut)
        argv = [*args, cut, *grid]
        binding = SnapshotBinding.seal(local_capture(probe, argv, root), provenance, MANIFEST, request)
        payload = binding.private_bytes(provenance, MANIFEST, request)
        resumed = run([probe, "--cardio-renal-resume-worker", *argv], root, payload, LIMIT)
        evidence = measure_fresh(reference, resumed, plan, int(cut), len(payload))
        return {**evidence, "trace_sha256": digest(resumed)}

    # Deterministic isolated runtime; no snapshot files or socket are used.
    with ThreadPoolExecutor(max_workers=3) as pool:
        results = list(pool.map(transfer, cuts))
    empty = subprocess.run([probe, "--cardio-renal-resume-worker", *args, cuts[0], *grid],
                           cwd=root, capture_output=True, input=b"", timeout=15, check=False)
    require(empty.returncode == 7 and not empty.stdout, "empty snapshot was not refused")
    return {"profile": profile[0], "baseline_sha256": digest(reference),
            "empty_snapshot_refused": True, "cuts": results}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("probe", "experimental-probe", "data"):
        parser.add_argument("--" + name, type=Path, required=True)
    for name in ("probe", "experimental-probe"):
        parser.add_argument("--" + name + "-sha256", required=True)
    args = parser.parse_args()
    require(args.probe_sha256 != args.experimental_probe_sha256, "need two distinct trusted builds")
    with TemporaryDirectory(prefix="simumonde-cardiorenal-fresh-") as work:
        root = Path(work)
        pristine = stage(args.probe, root / "probe", args.probe_sha256)
        experimental = stage(args.experimental_probe, root / "experimental-probe",
                             args.experimental_probe_sha256)
        data = root / "assets"
        actual, _ = snapshot_data(args.data, data)
        require(actual == MANIFEST, "native asset identity was not verified")
        cases = []
        for config in CASES:
            base = audit(pristine, args.probe_sha256, data, root, *config)
            candidate = audit(experimental, args.experimental_probe_sha256, data, root, *config)
            cases.append({"pristine": base, "experimental": candidate,
                          "same_uninterrupted_observations": base["baseline_sha256"] == candidate["baseline_sha256"]})
    print(json.dumps({"scope": "sampled-fictional-multi-condition-fresh-process-restore",
                      "pristine_sha256": args.probe_sha256, "experimental_sha256": args.experimental_probe_sha256,
                      "manifest_sha256": actual, "snapshot_bytes_distributed": False,
                      "checkpoint_equivalence_claimed": False, "clinical_validation": False,
                      "cases": cases}, sort_keys=True))


if __name__ == "__main__":
    main()
