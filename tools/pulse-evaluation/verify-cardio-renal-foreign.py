#!/usr/bin/env python3
"""Exercise both directions of native snapshot interchange as a private diagnostic only."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import runpy
import subprocess
from tempfile import TemporaryDirectory

from cardio_renal_restore_audit import LIMIT, Case, measure_fresh
from native_snapshot_binding import SnapshotBinding, summarize_interchange
from study_inputs import digest, require, snapshot_data

helper = runpy.run_path(str(Path(__file__).with_name("verify-cardio-renal-fresh.py")))
CASES, MANIFEST, stage, run, identity, local_capture = (helper[name] for name in
    ("CASES", "MANIFEST", "stage", "run", "identity", "local_capture"))


def audit_builds(producers, data, root, profile, coeff, window, grid, cuts):
    onset, withdrawal = map(int, window[:2])
    plan = Case(tuple(map(float, coeff)), onset, withdrawal, float(window[2]), tuple(map(int, grid)))
    args = [data, *profile, *coeff, *window]
    baselines = [run([probe, "--cardio-renal-pulmonary", *args, *grid], root, limit=LIMIT)
                 for probe, _ in producers]
    env = {"PATH": os.defpath, "LC_ALL": "C", "HOME": str(root), "TMPDIR": str(root)}

    def trace(probe, argv, payload, baseline, cut):
        resumed = subprocess.run([probe, "--cardio-renal-resume-worker", *argv],
                                 cwd=root, env=env, input=payload, capture_output=True, timeout=420)
        if resumed.returncode:
            require(not resumed.stdout and resumed.returncode in (5, 6, 7, 8),
                    "unexpected partial output or worker error")
            return {"completed": False, "native_status": resumed.returncode}
        require(not resumed.stderr, "unexpected worker diagnostics")
        return {"completed": True, **measure_fresh(baseline, resumed.stdout, plan, int(cut), len(payload)),
                "trace_sha256": digest(resumed.stdout)}

    def one(case):
        src, cut = case
        dst = 1 - src
        src_probe, src_id = producers[src]
        dst_probe, dst_id = producers[dst]
        argv = [*args, cut, *grid]
        request = identity(profile, coeff, window, grid, cut)
        binding = SnapshotBinding.seal(local_capture(src_probe, argv, root), src_id, MANIFEST, request)
        exact = trace(src_probe, argv, binding.private_bytes(src_id, MANIFEST, request), baselines[src], cut)
        require(exact["completed"], "same-build control did not complete")
        try:
            binding.private_bytes(dst_id, MANIFEST, request)
        except ValueError as denial:
            require(str(denial) == "cross-build restore is not authorized by the exact binding",
                    "unexpected exact-restore denial")
        else:
            raise ValueError("foreign snapshot accepted as same-build")
        foreign = trace(dst_probe, argv, binding.private_bytes(dst_id, MANIFEST, request, foreign_audit=True),
                        baselines[dst], cut)
        return {"source": src, "destination": dst, "cut_ms": int(cut), "phase": plan.phase(int(cut)),
                "same_build_control": exact, "foreign_diagnostic": foreign,
                "foreign_exact_path_refused": True}

    with ThreadPoolExecutor(max_workers=4) as pool:
        results = list(pool.map(one, ((src, cut) for src in (0, 1) for cut in cuts)))
    return {"profile": profile[0], "same_uninterrupted_observations": baselines[0] == baselines[1],
            "interchange": results}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("probe", "experimental-probe", "data"):
        parser.add_argument("--" + name, type=Path, required=True)
    for name in ("probe", "experimental-probe"):
        parser.add_argument("--" + name + "-sha256", required=True)
    args = parser.parse_args()
    require(args.probe_sha256 != args.experimental_probe_sha256, "need two distinct trusted builds")
    with TemporaryDirectory(prefix="simumonde-cardiorenal-foreign-") as work:
        root = Path(work)
        pristine = stage(args.probe, root / "probe", args.probe_sha256)
        experimental = stage(args.experimental_probe, root / "experimental-probe",
                             args.experimental_probe_sha256)
        data = root / "assets"
        actual, _ = snapshot_data(args.data, data)
        require(actual == MANIFEST, "native asset identity was not verified")
        providers = ((pristine, args.probe_sha256), (experimental, args.experimental_probe_sha256))
        cases = [audit_builds(providers, data, root, *config) for config in CASES]
    print(json.dumps({"scope": "sampled-fictional-cardiorenal-native-interchange-diagnostics",
                      "pristine_sha256": args.probe_sha256, "experimental_sha256": args.experimental_probe_sha256,
                      "manifest_sha256": actual, "snapshot_bytes_distributed": False,
                      "cross_build_equivalence_claimed": False, "clinical_validation": False,
                      "cases": cases, "by_direction": summarize_interchange(cases)}, sort_keys=True))


if __name__ == "__main__":
    main()
