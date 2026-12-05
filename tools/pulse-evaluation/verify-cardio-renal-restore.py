#!/usr/bin/env python3
"""Compare uninterrupted and restored fictional Pulse outputs on three control phases."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import runpy
import subprocess
from tempfile import TemporaryDirectory

from cardio_renal_restore_audit import LIMIT, Case, contrast_builds, measure, sampled_repair_gate
from study_inputs import digest, require, snapshot_data

helper = runpy.run_path(str(Path(__file__).with_name("verify-fictional-factorial.py")))
stage, run = (helper[name] for name in ("stage", "run"))
MANIFEST = "108bf3b2db3c286db762c08da2dfdc163329fe632ff398a45332763bbe40ab52"
CASES = (
    (("female", "43", "1.68", "65"), ("0.21", "0.23", "0.19"), ("2000", "23000", "0.16"),
     ("0", "1000", "2000", "4500", "15000", "23000", "27000", "43000", "76000"),
     ("1000", "15000", "27000")),
    (("male", "39", "1.76", "72"), ("0", "0", "0"), ("4000", "24000", "0.1"),
     ("0", "2000", "4000", "8000", "16000", "24000", "32000", "58000", "100000"),
     ("2000", "16000", "32000")),
)


def verify(probe, earlier, data, root, profile, coeff, window, grid, cuts):
    onset, withdrawal = map(int, window[:2])
    case = Case(tuple(map(float, coeff)), onset, withdrawal, float(window[2]), tuple(map(int, grid)))
    request = [data, *profile, *coeff, *window]
    check = subprocess.run([probe, "--cardio-renal-restore-audit", root / "not-installed",
                            *profile, *coeff, *window, str(onset), *grid], cwd=root,
                           capture_output=True, timeout=5, check=False)
    require(check.returncode == 2 and not check.stdout and not check.stderr,
            "a cut coinciding with a command was not rejected before native access")
    with ThreadPoolExecutor(max_workers=4) as pool:
        baseline = pool.submit(run, [probe, "--cardio-renal-pulmonary", *request, *grid],
                               root, limit=LIMIT)
        resumes = [pool.submit(run, [probe, "--cardio-renal-restore-audit", *request, cut, *grid],
                               root, limit=LIMIT) for cut in cuts]
        expected = baseline.result()
        results = []
        for cut, job in zip(cuts, resumes, strict=True):
            raw = job.result()
            results.append({**measure(expected, raw, case, int(cut)), "trace_sha256": digest(raw)})
    require([c["phase"] for c in results] == ["before", "active", "after"],
            "missing sampled phase")
    prior = None
    if earlier is not None:
        raw = run([earlier, "--cardio-renal-pulmonary", *request, *grid], root, limit=LIMIT)
        require(raw == expected, "the native sparse running path changed compared with the prior binary")
        prior = True
    input_body = "\n".join(("\t".join(profile), "\t".join(coeff), "\t".join(window),
                            "\t".join(grid), "\t".join(cuts), "")).encode("ascii")
    return {"profile": profile[0], "multi_condition": tuple(map(float, coeff)) != (0., 0., 0.),
            "input_sha256": digest(input_body),
            "baseline_sha256": digest(expected), "previous_sparse_run_bit_exact": prior,
            "command_boundary_cut_refused": True, "cuts": results}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--probe", type=Path, required=True)
    parser.add_argument("--probe-sha256", required=True)
    parser.add_argument("--data", type=Path, required=True)
    parser.add_argument("--prior-probe", type=Path)
    parser.add_argument("--prior-probe-sha256")
    parser.add_argument("--experimental-probe", type=Path)
    parser.add_argument("--experimental-probe-sha256")
    parser.add_argument("--require-sampled-repair", action="store_true")
    args = parser.parse_args()
    require((args.prior_probe is None) == (args.prior_probe_sha256 is None),
            "a prior binary requires an expected digest")
    require((args.experimental_probe is None) == (args.experimental_probe_sha256 is None),
            "an experimental binary requires an expected digest")
    require(not args.require_sampled_repair or args.experimental_probe is not None,
            "a repair gate requires two independently verified builds")
    if args.experimental_probe is not None:
        require(args.probe_sha256 != args.experimental_probe_sha256,
                "pristine and experimental hashes must differ")
    comparison = None
    experimental = None
    with TemporaryDirectory(prefix="simumonde-cardiorenal-restore-") as work:
        root = Path(work)
        probe = stage(args.probe, root / "probe", args.probe_sha256)
        prior = None
        if args.prior_probe is not None:
            prior = stage(args.prior_probe, root / "prior-probe", args.prior_probe_sha256)
        data = root / "assets"
        actual, _ = snapshot_data(args.data, data)
        require(actual == MANIFEST, "native asset identity was not verified")
        records = [verify(probe, prior, data, root, *case) for case in CASES]
        if args.experimental_probe is not None:
            candidate = stage(args.experimental_probe, root / "experimental-probe",
                              args.experimental_probe_sha256)
            experimental = [verify(candidate, None, data, root, *case) for case in CASES]
            comparison = contrast_builds(records, experimental)
    passed = sampled_repair_gate(comparison) if comparison is not None else None
    print(json.dumps({"scope": "sampled-fictional-multi-condition-native-restore-diagnostics",
                      "probe_sha256": args.probe_sha256, "data_manifest_sha256": actual,
                      "prior_probe_sha256": args.prior_probe_sha256, "comparison": "exact-f64-bits",
                      "checkpoint_equivalence_claimed": False, "clinical_validation": False,
                      "cases": records, "experimental_probe_sha256": args.experimental_probe_sha256,
                      "experimental_cases": experimental, "build_comparison": comparison,
                      "sampled_repair_gate_passed": passed,
                      "deployed_provider_changed": False}, sort_keys=True))
    if args.require_sampled_repair and not passed:
        raise SystemExit(3)


if __name__ == "__main__":
    main()
