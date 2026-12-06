#!/usr/bin/env python3
"""Verify the installed numerical PBPK reference with optional local native assets."""
import argparse
import base64
import os
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import zipfile


HERE = Path(__file__).resolve().parent
sys.dont_write_bytecode = True
KIT = runpy.run_path(str(HERE / "p01-offline-kit.py"))
INSTALL = runpy.run_path(str(HERE / "install-p01-api-runtime.py"))
RECEIPT = runpy.run_path(str(HERE / "verify-pbpk-reference-receipt.py"))
MODEL = "29f3feccb710c0c4c9e832da89c63b68d8c356809dd12fdc6f1d585d679a0fe9"
SCOPE = "fictional-numerical-reference-only"
PATHS = ("model", "road_module", "python_library")


def run_command(command, root, source, limit):
    completed = subprocess.run(command, input=source, cwd=root, capture_output=True, timeout=70,
                               env={"PATH": "/does-not-exist", "LC_ALL": "C", "HOME": str(root)},
                               check=True)
    KIT["require"](not completed.stderr and 0 < len(completed.stdout) <= limit
                   and completed.stdout.isascii(), "invalid installed reference output")
    return completed.stdout


def check_contract(raw):
    sources = ("Cve_icg", "Car_icg", "Cli_plasma_icg", "LI__icg")
    header = (f"simumonde-pbpk-reference-contract-v1\t{SCOPE}\tnot-executed\n"
              "request\tsimumonde-pbpk-reference-pair-v1\n"
              "result\tsimumonde-pbpk-reference-native-v1\n"
              f"model-sha256\t{MODEL}\n"
              "engine\troadrunner\t2.11.0\tprovider-availability-unchecked\n"
              "profile\treference-circulation-permille\t850\t1150\n"
              "profile\talternate-circulation-permille\t850\t1150\n"
              "profile-policy\tdistinct-integers\n"
              "grid\thalf-model-minute\t0\t40\t1\n"
              "algorithm\tCVODE\n"
              "algorithm\tRK45\n")
    channels = "".join(f"channel\t{i}\t{name}\t{source}\tnormalized-ratio\n"
                       for i, (name, source) in enumerate(zip(RECEIPT["CHANNELS"], sources, strict=True)))
    exclusions = "excludes\tpatient\tdisease\tadministration\ttreatment\toutcome\n"
    KIT["require"](raw == (header + channels + exclusions).encode("ascii"),
                   "installed PBPK output contract mismatch")


def run(args):
    supplied = [getattr(args, name) is not None for name in PATHS]
    require = KIT["require"]
    require((args.execute and all(supplied)) or (not args.execute and not any(supplied)),
            "native execution requires three explicit local paths; preflight accepts none")
    manifest, blobs = KIT["check_kit"](args.kit, args.kit_sha256, args.expect_revision, with_pbpk=True)
    pin = manifest["members"][KIT["ARCHIVE"]]["sha256"]
    source = KIT["read_regular"](args.request, 192)
    operator = [getattr(args, name).resolve(strict=True) for name in PATHS] if args.execute else None
    if operator:
        model, module, library = operator
        require(model.is_file() and module.is_dir() and library.is_dir(),
                "unexpected local operator path types")
        require(KIT["sha"](KIT["read_regular"](model, 1024 * 1024)) == MODEL,
                "operator model digest mismatch")
    with tempfile.TemporaryDirectory(prefix="simumonde-pbpk-reference-") as directory:
        root = Path(directory)
        extracted = root / "kit"
        KIT["extract_fresh"](extracted, blobs)
        verify = INSTALL["VERIFY"]
        evidence, files = verify.verified_archive(extracted / KIT["ARCHIVE"], pin,
                                                   args.expect_revision, verify.host_libc())
        target = root / "installed"
        INSTALL["FORMAT"].write_members(target, files, INSTALL["PACKAGE"].PROGRAM)
        binary = target / INSTALL["PACKAGE"].PROGRAM
        check_contract(run_command([binary, "pbpk-reference-describe"], root, b"", 1024))
        header = f"simumonde-pbpk-reference-preflight-v1\t{SCOPE}\t{MODEL}\t".encode("ascii")
        preflight = run_command([binary, "pbpk-reference-check-stdin"], root, source, 256)
        engine = "roadrunner-pbpk-reference-2.11.0"
        routed_request = f"simumonde-fictional-study-router-v1\nengine\t{engine}\n\n".encode() + source
        routed_prefix = (f"simumonde-fictional-study-route-v1\t{engine}\t"
                         "published-pbpk-fictional-numerical-reference-only\t").encode()
        check_envelope = routed_prefix + b"contract-only-not-executed\tno-fallback-no-coupling\n"
        routed_check = run_command([binary, "local-study-check-stdin"], root, routed_request, 512)
        require(routed_check == check_envelope + preflight, "direct and routed preflight differ")
        require(preflight.startswith(header) and preflight.endswith(b"\tnot-executed\n"),
                "installed reference preflight does not match the model")
        report = {"schema": "simumonde-p01-published-pbpk-kit-receipt-v1", "scope": SCOPE,
                  "revision": args.expect_revision, "kit_sha256": args.kit_sha256,
                  "runtime_sha256": pin, "binary_sha256": evidence["executable_sha256"],
                  "request_sha256": KIT["sha"](source), "model_sha256": MODEL,
                  "preflight": preflight.decode("ascii").strip(),
                  "native_executed": args.execute, "clinical_validation": False,
                  "administration_simulated": False, "includes_vendor_assets": False,
                  "release_authorized": False}
        if operator:
            model, module, library = operator
            worker = extracted / "tools/roadrunner-evaluation/worker_pbpk_reference_stdio.py"
            native = [binary, "pbpk-reference-run-stdin", Path(sys.executable).resolve(strict=True),
                      worker, module, library, model]
            first = run_command(native, root, source, 20 * 1024)
            shared = [binary, "local-study-run-stdin", *native[2:]]
            second = run_command(shared, root, routed_request, 21 * 1024)
            run_envelope = routed_prefix + b"native-result\tno-fallback-no-coupling\n"
            require(second == run_envelope + first, "direct and routed installed native executions disagree")
            report.update(result_sha256=KIT["sha"](first), exact_process_repeats=2,
                          result_base64=base64.b64encode(first).decode("ascii"))
        raw = KIT["canonical"](report)
        RECEIPT["verified"](raw, KIT["sha"](raw), args.kit_sha256, args.expect_revision, source, args.execute)
        return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--kit", required=True, type=Path)
    parser.add_argument("--kit-sha256", required=True)
    parser.add_argument("--expect-revision", required=True)
    parser.add_argument("--request", required=True, type=Path)
    parser.add_argument("--execute", action="store_true")
    for flag in PATHS:
        parser.add_argument("--" + flag.replace("_", "-"), type=Path)
    parser.add_argument("--receipt", type=Path)
    args = parser.parse_args()
    try:
        KIT["require"](args.receipt is None or not os.path.lexists(args.receipt),
                       "private receipt already exists")
        report = KIT["canonical"](run(args))
        if args.receipt is not None:
            KIT["publish_new"](args.receipt, report)
        sys.stdout.buffer.write(report)
    except (OSError, ValueError, TypeError, KeyError, RecursionError, zipfile.BadZipFile, subprocess.SubprocessError) as error:
        parser.exit(2, f"private PBPK kit refused: {error}\n")


if __name__ == "__main__":
    main()
