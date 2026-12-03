#!/usr/bin/env python3
"""Verify a pinned core runtime and source SDK pair before writing a local candidate manifest."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import runpy
import subprocess
import sys
import tarfile
import tempfile

HERE = Path(__file__).resolve().parent
REPO = HERE.parent
EXPORTER = HERE / "export-native-headless.py"
SDK = HERE / "package-native-core-sdk.py"
SELF = Path(__file__).name


def require(condition, message):
    if not condition:
        raise ValueError(message)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def validate_inputs(args):
    for pin in (args.runtime_sha256, args.runtime_provenance_sha256, args.sdk_sha256):
        require(re.fullmatch(r"[a-f0-9]{64}", pin), "expected independent lowercase SHA-256 pin")
    require(re.fullmatch(r"(?:[a-f0-9]{40}|[a-f0-9]{64})", args.expect_revision),
            "expected complete trusted Git revision")
    require(re.fullmatch(r"[a-z0-9_]+-unknown-linux-(?:gnu|musl)", args.expect_target),
            "expected a supported native Linux target")
    require(args.output.suffix == ".json", "candidate output must be a fresh JSON filename")


def snapshot(read, directory, files):
    """Capture each bounded regular input once; every later check uses these bytes."""
    directory.mkdir()
    for path, limit in files:
        (directory / path.name).write_bytes(read(path, limit))
    return directory / files[0][0].name


def prepare(args, work):
    runtime_tools = runpy.run_path(str(EXPORTER))
    sdk_tools = runpy.run_path(str(SDK))
    target, toolchain = runtime_tools["rust_toolchain"]()
    pinned_toolchain = sdk_tools["TOOLCHAIN"]
    require(target == args.expect_target, "candidate target differs from the native Rust host")
    require(toolchain["rustc"] == toolchain["cargo"] == pinned_toolchain,
            "candidate uses a different toolchain than the pinned SDK acceptance")

    read = sdk_tools["regular"]
    runtime_provenance = runtime_tools["provenance_path"](args.runtime)
    runtime = snapshot(read, work / "runtime", [
        (args.runtime, runtime_tools["ARCHIVE_LIMIT"]),
        (args.runtime.with_suffix(".tar.sha256"), 192),
        (runtime_provenance, runtime_tools["REPORT_LIMIT"]),
    ])
    sdk = snapshot(read, work / "source-sdk", [
        (args.sdk, sdk_tools["LIMIT"]),
        (args.sdk.with_suffix(".tar.sha256"), 192),
    ])
    require(sha(runtime.read_bytes()) == args.runtime_sha256,
            "runtime archive differs from its independent pin")
    require(sha(sdk.read_bytes()) == args.sdk_sha256, "SDK archive differs from its independent pin")
    provenance_path = runtime_tools["provenance_path"](runtime)
    require(sha(provenance_path.read_bytes()) == args.runtime_provenance_sha256,
            "runtime provenance differs from its independent pin")

    inspected = runtime_tools["inspect"](runtime, "core")
    provenance = runtime_tools["verify_provenance"](runtime, inspected)
    require(inspected["sha256"] == args.runtime_sha256 and inspected["target"] == target
            and provenance["toolchain"] == toolchain,
            "runtime profile, target or canonical toolchain differs from the selected build")
    require(provenance.get("source", {}).get("revision") == args.expect_revision,
            "runtime provenance does not identify the expected checked Git source")

    # A report and pinned bytes do not themselves prove the claimed build
    # source. Require an independent actual local rebuild at the trusted
    # revision through the existing extracted-runtime acceptance.
    rebuild = json.loads(subprocess.check_output(
        [sys.executable, EXPORTER, "rebuild-check", runtime, "--expect", "core",
         "--expect-revision", args.expect_revision],
        cwd=REPO, env=os.environ | {"CARGO_NET_OFFLINE": "true"}, timeout=300,
    ))
    require(rebuild["matched"] is True and rebuild["sha256"] == args.runtime_sha256
            and rebuild["source"] == provenance["source"],
            "runtime rebuild did not prove the advertised candidate")
    sdk_report = sdk_tools["verify"](args.expect_revision, sdk)
    built = sdk_report["offline"]
    require(sdk_report["verified"] is True and sdk_report["sha256"] == args.sdk_sha256
            and sdk_report["revision"] == provenance["source"]["revision"]
            and built["host"] == target
            and built["rustc"].startswith(f"rustc {pinned_toolchain} ({toolchain['rustc_commit'][:9]} "),
            "SDK evidence is not for the same revision, verifying host and toolchain")

    return {
        "format": "simumonde-core-delivery-candidate-v1",
        "scope": "standalone core runtime and trusted local Rust source SDK; no signature or publication",
        "revision": args.expect_revision,
        "verified_native_target": target,
        "toolchain": toolchain,
        "runtime": {
            "archive": runtime.name,
            "bytes": runtime.stat().st_size,
            "sha256": args.runtime_sha256,
            "provenance": provenance_path.name,
            "provenance_sha256": args.runtime_provenance_sha256,
            "source": rebuild["source"],
            "members": inspected["members"],
            "offline_rebuild_matched": True,
        },
        "source_sdk": {
            "archive": sdk.name,
            "bytes": sdk_report["bytes"],
            "sha256": args.sdk_sha256,
            "source_artifact_target": "target-independent",
            "members": sdk_report["members"],
            "offline_acceptance": built,
        },
        "recheck": {
            "cwd": "trusted checkout at the stated Git revision",
            "environment": {"CARGO_NET_OFFLINE": "true"},
            "command": ["python3", f"scripts/{SELF}", "--runtime", runtime.name,
                        "--runtime-sha256", args.runtime_sha256,
                        "--runtime-provenance-sha256", args.runtime_provenance_sha256,
                        "--sdk", sdk.name, "--sdk-sha256", args.sdk_sha256,
                        "--expect-revision", args.expect_revision, "--expect-target", target,
                        "--output", "another-candidate.json"],
        },
    }


def publish(args):
    validate_inputs(args)
    destination = args.output.parent.resolve(strict=True) / args.output.name
    if os.path.lexists(destination):
        raise FileExistsError("choose a fresh candidate manifest path")
    with tempfile.TemporaryDirectory(prefix=".simumonde-core-candidate-", dir=destination.parent) as temp:
        work = Path(temp)
        report = prepare(args, work)
        raw = (json.dumps(report, ensure_ascii=True, indent=2, sort_keys=True) + "\n").encode("ascii")
        stage = work / "candidate.json"
        with stage.open("xb") as file:
            file.write(raw)
            file.flush()
            os.fsync(file.fileno())
        # Publish only the finalized manifest, never the temporary payloads.
        # Hard linking fails even when a destination appears during preflight.
        os.link(stage, destination)
    return raw


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runtime", required=True, type=Path)
    parser.add_argument("--sdk", required=True, type=Path)
    parser.add_argument("--runtime-sha256", required=True)
    parser.add_argument("--runtime-provenance-sha256", required=True)
    parser.add_argument("--sdk-sha256", required=True)
    parser.add_argument("--expect-revision", required=True)
    parser.add_argument("--expect-target", required=True)
    parser.add_argument("--output", required=True, type=Path)
    try:
        raw = publish(parser.parse_args())
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError, tarfile.TarError) as error:
        parser.exit(1, f"core delivery preflight failed: {error}\n")
    sys.stdout.buffer.write(raw)


if __name__ == "__main__":
    main()
