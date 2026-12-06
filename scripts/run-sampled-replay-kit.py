#!/usr/bin/env python3
"""Verify a private P01 replay kit; execute only two explicitly pinned local probes."""
import argparse
import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import zipfile

sys.dont_write_bytecode = True
MATRIX = "tools/pulse-evaluation/fixtures/oxygen-cycle-fictional-matrix.tsv"
WORKER = "tools/pulse-evaluation/verify-oxygen-cycle-experiment.py"
NATIVE = ("pristine", "pristine_sha256", "candidate", "candidate_sha256", "data", "candidate_layout")
WIRE_LIMIT = 128 * 1024


def load(name, file):
    spec = importlib.util.spec_from_file_location(name, Path(__file__).with_name(file))
    code = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(code)
    return code


KIT = load("_replay_kit", "p01-offline-kit.py")
INSTALL = load("_replay_install_api", "install-p01-api-runtime.py")


def validate(args):
    chosen = [getattr(args, key) is not None for key in NATIVE]
    KIT.require((args.execute and all(chosen)) or (not args.execute and not any(chosen)),
                "native execution requires every explicit argument; preflight accepts none")
    if args.execute:
        KIT.require(all(KIT.DIGEST.fullmatch(pin) for pin in (args.pristine_sha256, args.candidate_sha256))
                    and args.pristine_sha256 != args.candidate_sha256,
                    "trusted distinct pristine and patched executable digests are required")
        KIT.require(args.candidate_layout in ("pinned-worktree", "source-export"),
                    "expected an explicit recognized candidate source layout")


def invoke(argv, root, limit, timeout):
    child = subprocess.run(
        argv, cwd=root, stdin=subprocess.DEVNULL, capture_output=True, check=True, timeout=timeout,
        env={"PATH": "/does-not-exist", "LC_ALL": "C", "HOME": str(root), "TMPDIR": str(root)},
    )
    KIT.require(not child.stderr and 0 < len(child.stdout) <= limit and child.stdout.isascii(),
                "unexpected installed replay process output")
    return child.stdout


def validate_receipt(raw, args, expected_matrix):
    evidence = json.loads(raw)
    KIT.require(evidence["scope"] == "operator-authored-fictional-snapshot-matrix-only"
                and evidence["candidate_source_layout"] == args.candidate_layout
                and evidence["pristine_sha256"] == args.pristine_sha256
                and evidence["candidate_sha256"] == args.candidate_sha256
                and evidence["matrix_sha256"] == expected_matrix,
                "native receipt does not bind the exact checked inputs")
    comp = evidence["compatibility"]
    observed = evidence["observed_coverage"]
    cases = observed["cases"]
    KIT.require(evidence["native_state_distributed"] is False
                and evidence["clinical_validation"] is False
                and evidence["general_replay_guarantee"] is False
                and comp["legacy_exact_replay_supported"] is False
                and comp["public_checkpoint_input_allowed"] is False
                and comp["production_provider_changed"] is False
                and comp["sampled_repair_demonstrated_for_every_case"] is True
                and observed["guarantees_other_checkpoints"] is False,
                "native receipt promotes the qualification beyond its sampled scope")
    KIT.require([item["case_id"] for item in cases] == [f"case-{i:02}" for i in range(1,7)]
                and [item["postcut_pairs"] for item in cases] == [12, 11, 9, 9, 9, 9]
                and [item["cut_ms"] for item in cases] == [10000, 20000, 3700, 12300, 19200, 21600]
                and sum(item["postcut_pairs"] for item in cases) == observed["pair_count"] == 59
                and all(item["pristine_difference_observed"] is True
                        and item["experimental_matches_same_process_samples"] is True
                        and item["experimental_matches_new_process_samples"] is True
                        and item["uninterrupted_samples_match_between_builds"] is True for item in cases)
                and comp["observed_legacy_divergence_cases"] ==
                    sum(item["legacy_difference_observed"] is True for item in cases),
                "native receipt does not prove the full fixed sampled matrix")
    return {"case_count": len(cases), "sample_pairs": observed["pair_count"],
            "observed_legacy_divergence_cases": comp["observed_legacy_divergence_cases"],
            "sampled_repair": True, "receipt_sha256": KIT.sha(raw)}


def run(args):
    validate(args)
    manifest, blobs = KIT.check_kit(args.kit, args.kit_sha256, args.expect_revision, with_replay=True)
    runtime_digest = manifest["members"][KIT.ARCHIVE]["sha256"]
    matrix_digest = manifest["members"][MATRIX]["sha256"]
    with tempfile.TemporaryDirectory(prefix="simumonde-sampled-replay-kit-") as directory:
        root = Path(directory)
        extracted = root / "kit"
        KIT.extract_fresh(extracted, blobs)
        runtime_manifest, files = INSTALL.VERIFY.verified_archive(
            extracted / KIT.ARCHIVE, runtime_digest, args.expect_revision, INSTALL.VERIFY.host_libc())
        installed = root / "installed"
        INSTALL.FORMAT.write_members(installed, files, INSTALL.PACKAGE.PROGRAM)
        binary = installed / INSTALL.PACKAGE.PROGRAM
        preflight = invoke([binary, "capabilities", "pulse-4.4.0"], root, 8192, 20)
        KIT.require(preflight.splitlines()[0] ==
                    b"simumonde-provider-capabilities-v1\tpulse-4.4.0\tsynthetic-technical-only\tinstallation-unchecked",
                    "unexpected installed offline contract")
        report = {"schema": "simumonde-p01-sampled-replay-kit-report-v1",
                  "revision": args.expect_revision, "kit_sha256": args.kit_sha256,
                  "runtime_sha256": runtime_digest, "program_sha256": runtime_manifest["executable_sha256"],
                  "matrix_sha256": matrix_digest, "native_executed": False, "clinical_validation": False,
                  "public_checkpoint_input_allowed": False, "legacy_exact_replay_supported": False,
                  "general_replay_guarantee": False, "delivery_authorized": False}
        if not args.execute:
            return report
        prime, patch, data = (p.resolve(strict=True) for p in (args.pristine, args.candidate, args.data))
        KIT.require(prime.is_file() and patch.is_file() and data.is_dir(),
                    "expected two local native executable paths and pinned data directory")
        python = Path(sys.executable).resolve(strict=True)
        proof = invoke([
            python, "-B", "-E", "-s", extracted / WORKER,
            "--pristine", prime, "--pristine-sha256", args.pristine_sha256,
            "--candidate", patch, "--candidate-sha256", args.candidate_sha256, "--data", data,
            "--candidate-layout", args.candidate_layout, "--matrix", extracted / MATRIX,
            "--require-sampled-repair",
        ], root, WIRE_LIMIT, 600)
        report.update(validate_receipt(proof, args, matrix_digest))
        report["native_executed"] = True
        return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("kit", type=Path)
    parser.add_argument("--kit-sha256", required=True)
    parser.add_argument("--expect-revision", required=True)
    parser.add_argument("--execute", action="store_true")
    for option in ("pristine", "candidate", "data"):
        parser.add_argument(f"--{option}", type=Path)
    for option in ("pristine", "candidate"):
        parser.add_argument(f"--{option}-sha256")
    parser.add_argument("--candidate-layout", choices=("source-export", "pinned-worktree"))
    args = parser.parse_args()
    try:
        report = run(args)
    except (OSError, ValueError, TypeError, KeyError, zipfile.BadZipFile, subprocess.SubprocessError) as error:
        parser.exit(2, f"sampled replay kit refused: {error}\n")
    print(KIT.canonical(report).decode("ascii").strip())


if __name__ == "__main__":
    main()
