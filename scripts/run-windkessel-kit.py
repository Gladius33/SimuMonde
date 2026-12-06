#!/usr/bin/env python3
"""Verify an installed fixed numerical reference, without distributing the native engine."""
import argparse
from decimal import Decimal
import importlib.util
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import zipfile

sys.dont_write_bytecode = True
MODES = {"known-phase": 5034, "uniform-fine": 1_000_000}
NATIVE_INPUTS = ("fmu", "fmu_sha256", "bindings", "native_libraries", "direct", "direct_sha256")
SCOPE = "fixed-educational-component-only"
NUMBER = re.compile(rb"[0-9]{1,6}(?:\.[0-9]{1,360})?(?:[eE][+-]?[0-9]{1,3})?")


def load(name, file):
    spec = importlib.util.spec_from_file_location(name, Path(__file__).with_name(file))
    code = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(code)
    return code


KIT = load("_windkessel_install_kit", "p01-offline-kit.py")
INSTALL = load("_windkessel_install_api", "install-p01-api-runtime.py")


def input_mode(request):
    for mode in MODES:
        if request == f"simumonde-windkessel-reference-stdin-v1\nsetting\t{mode}\n".encode("ascii"):
            return mode
    raise ValueError("unsupported fixed preflight request")


def validate(args):
    chosen = [getattr(args, key) is not None for key in NATIVE_INPUTS]
    KIT.require((args.execute and all(chosen)) or (not args.execute and not any(chosen)),
                "native operation requires all explicit operator values; preflight accepts none")
    if args.execute:
        KIT.require(all(KIT.DIGEST.fullmatch(x) for x in (args.fmu_sha256, args.direct_sha256)),
                    "expected approved digests for FMI artifact and direct reference")


def invoke(argv, root, request):
    child = subprocess.run(argv, input=request, cwd=root,
                           env={"PATH": "/does-not-exist", "LC_ALL": "C", "HOME": str(root), "TMPDIR": str(root)},
                           timeout=95, capture_output=True, check=True)
    KIT.require(not child.stderr and 0 < len(child.stdout) <= 1024 and child.stdout.isascii(),
                "unexpected installed fixed reference execution output")
    return child.stdout


def preflight(output, mode):
    expected = f"simumonde-windkessel-reference-preflight-v1\t{mode}\t{MODES[mode]}\t{SCOPE}\tnot-executed\n"
    KIT.require(output == expected.encode("ascii"), "unexpected installed preflight")


def metrics(raw, mode, fmu_sha, direct_sha):
    lines = raw.split(b"\n")
    header = f"simumonde-windkessel-reference-comparison-v1\t{mode}\t{fmu_sha}\t{direct_sha}\t{SCOPE}"
    KIT.require(len(lines) == 6 and lines[:2] == [header.encode("ascii"), b"original-bounds\t1\t0.00000001"]
                and lines[4:] == [b"complete\t251\taccepted\tnot-clinical-validation", b""],
                "comparison does not bind this fixture, scope, grid and bounds")
    errors = {}
    for line, label, bound in zip(lines[2:4], (b"max-pressure-Pa", b"max-flow-m3-s"),
                                  (Decimal("1"), Decimal("0.00000001")), strict=True):
        pair = line.split(b"\t")
        KIT.require(len(pair) == 3 and pair[0] == label and NUMBER.fullmatch(pair[1])
                    and re.fullmatch(rb"0|[1-9][0-9]{0,3}", pair[2]),
                    "invalid installed comparison metric")
        measured = pair[1].decode("ascii")
        KIT.require(0 <= Decimal(measured) <= bound, "installed comparison exceeds its original bounds")
        time = int(pair[2])
        KIT.require(time <= 5000 and time % 20 == 0, "installed comparison metric outside the measured grid")
        errors[label.decode("ascii")] = {"maximum": measured, "time_ms": time}
    return errors


def run(args):
    validate(args)
    request = KIT.read_regular(args.request, 128)
    mode = input_mode(request)
    manifest, blobs = KIT.check_kit(args.kit, args.kit_sha256, args.expect_revision, with_windkessel=True)
    runtime_digest = manifest["members"][KIT.ARCHIVE]["sha256"]
    with tempfile.TemporaryDirectory(prefix="simumonde-windkessel-kit-") as directory:
        root = Path(directory)
        extracted = root / "kit"
        KIT.extract_fresh(extracted, blobs)
        runtime_manifest, files = INSTALL.VERIFY.verified_archive(
            extracted / KIT.ARCHIVE, runtime_digest, args.expect_revision, INSTALL.VERIFY.host_libc())
        installed = root / "installed"
        INSTALL.FORMAT.write_members(installed, files, INSTALL.PACKAGE.PROGRAM)
        binary = installed / INSTALL.PACKAGE.PROGRAM
        preflight(invoke([binary, "windkessel-reference-check-stdin"], root, request), mode)
        report = {"schema": "simumonde-p01-windkessel-kit-report-v1", "revision": args.expect_revision,
                  "scope": SCOPE, "kit_sha256": args.kit_sha256, "runtime_sha256": runtime_digest,
                  "program_sha256": runtime_manifest["executable_sha256"], "request_sha256": KIT.sha(request),
                  "mode": mode, "native_executed": False, "clinical_validation": False,
                  "delivery_authorized": False, "includes_vendor_assets": False}
        if not args.execute:
            return report
        fmu_bytes = KIT.read_regular(args.fmu, 64 * 1024 * 1024)
        KIT.require(KIT.sha(fmu_bytes) == args.fmu_sha256, "wrong approved FMI artifact identity")
        private_fmu = root / "approved-fixed-component.fmu"
        with private_fmu.open("xb") as file:
            file.write(fmu_bytes)
        private_fmu.chmod(0o400)
        bindings, libraries, direct = (p.resolve(strict=True) for p in (args.bindings, args.native_libraries, args.direct))
        KIT.require(all(p.is_dir() for p in (bindings, libraries, direct)), "expected local trusted input directories")
        worker = extracted / "tools/physiolibrary-evaluation/windkessel-local-worker.py"
        python = Path(sys.executable).resolve(strict=True)
        cmd = [binary, "windkessel-reference-compare-stdin", python, worker, private_fmu, args.fmu_sha256,
               bindings, libraries, direct, args.direct_sha256]
        first = invoke(cmd, root, request)
        errors = metrics(first, mode, args.fmu_sha256, args.direct_sha256)
        second = invoke(cmd, root, request)
        KIT.require(first == second, "installed fixed comparison repetitions differ")
        return report | {"native_executed": True, "native_repetitions": 2, "observations_per_run": 251,
                         "fmu_sha256": args.fmu_sha256, "direct_manifest_sha256": args.direct_sha256,
                         "comparison_sha256": KIT.sha(first), "original_bounds_accepted": True, "errors": errors}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--kit", required=True, type=Path)
    parser.add_argument("--kit-sha256", required=True)
    parser.add_argument("--expect-revision", required=True)
    parser.add_argument("--request", required=True, type=Path)
    parser.add_argument("--execute", action="store_true")
    parser.add_argument("--fmu", type=Path)
    parser.add_argument("--fmu-sha256")
    parser.add_argument("--bindings", type=Path)
    parser.add_argument("--native-libraries", type=Path)
    parser.add_argument("--direct", type=Path)
    parser.add_argument("--direct-sha256")
    parser.add_argument("--receipt", type=Path)
    try:
        args = parser.parse_args()
        KIT.require(args.receipt is None or not os.path.lexists(args.receipt), "private receipt already exists")
        report = KIT.canonical(run(args))
        if args.receipt is not None:
            KIT.publish_new(args.receipt, report)
        sys.stdout.buffer.write(report)
    except (OSError, ValueError, TypeError, KeyError, zipfile.BadZipFile, subprocess.SubprocessError) as error:
        parser.exit(2, f"private fixed reference kit refused: {error}\n")


if __name__ == "__main__":
    main()
