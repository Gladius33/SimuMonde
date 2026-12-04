#!/usr/bin/env python3
"""Build a deterministic, development-only native P01 recipient kit."""

import argparse
import hashlib
import hmac
import importlib.util
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tarfile
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
KIT_LIMIT = 33 * 1024 * 1024
INSTALLER_LIMIT = 64 * 1024
INSTALLER_NAME = "install-p01-runtime.py"
SCHEMA = "simumonde-p01-recipient-kit-v1"


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def pinned_installer(revision):
    """Load only the bounded installer from the exact supplied local commit."""
    env = os.environ | {"GIT_NO_REPLACE_OBJECTS": "1"}

    def git(*args):
        return subprocess.check_output(["git", *args], cwd=ROOT, env=env, timeout=15)

    require(git("cat-file", "-t", revision).strip() == b"commit",
            "expected revision is not a local Git commit")
    object_spec = f"{revision}:scripts/{INSTALLER_NAME}"
    require(git("cat-file", "-t", object_spec).strip() == b"blob",
            "pinned installer is not a Git blob")
    size = int(git("cat-file", "-s", object_spec).strip())
    require(0 < size <= INSTALLER_LIMIT, "pinned installer exceeds its size bound")
    raw = git("show", object_spec)
    require(len(raw) == size, "pinned installer byte count changed")
    local = Path(__file__).with_name(INSTALLER_NAME)
    require(local.read_bytes().replace(b"\r\n", b"\n") == raw.replace(b"\r\n", b"\n"),
            "use a trusted checkout whose installer matches the chosen revision")
    spec = importlib.util.spec_from_file_location("_p01_runtime_installer", local)
    verify = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(verify)
    return raw, verify


def instructions(revision, target, runtime_digest):
    return (
        "SimuMonde P01 native recipient kit (development only)\n"
        "Intended use: fictional simulation only. Not clinically validated;\n"
        "do not use with patient data, in diagnosis, or in treatment.\n\n"
        f"Native target: {target}\n"
        f"Source revision: {revision}\n"
        f"Inner runtime SHA-256: {runtime_digest}\n\n"
        "Before extracting or running anything, verify the outer ZIP against\n"
        "its expected digest received through a trusted channel. Check that\n"
        "the expected revision and inner archive digest match trusted values.\n"
        "The values inside this ZIP are not an independent trust source.\n\n"
        "After verification, extract the four files to a fresh directory,\n"
        "then run from that directory with Python 3 (Python on Windows):\n\n"
        "  python3 install-p01-runtime.py install runtime.tar --install-dir p01-runtime-installed "
        f"--expect-sha256 {runtime_digest} --expect-revision {revision}\n\n"
        "Choose a new installation directory under a parent you control.\n"
        "Installation verifies and copies files; it does not start the program.\n"
        "See the installed README.txt for bounded synthetic exercises.\n"
        "This kit does not claim publication, release readiness or clinical fitness.\n"
    ).encode("ascii")


def canonical_zip(file_path, files):
    with zipfile.ZipFile(file_path, "w", compression=zipfile.ZIP_STORED, allowZip64=False) as archive:
        for name, raw in sorted(files.items()):
            entry = zipfile.ZipInfo(name, date_time=(1980, 1, 1, 0, 0, 0))
            entry.compress_type = zipfile.ZIP_STORED
            entry.create_system = 3
            entry.create_version = 20
            entry.extract_version = 20
            entry.external_attr = 0o100644 << 16
            archive.writestr(entry, raw)


def build(runtime, expected_sha, revision, output):
    require(re.fullmatch(r"[a-f0-9]{64}", expected_sha), "expected a lowercase archive SHA-256")
    require(re.fullmatch(r"[a-f0-9]{40}|[a-f0-9]{64}", revision), "expected a full lowercase Git revision")
    parent = output.parent.resolve(strict=True)
    require(output.name not in {"", ".", ".."}, "expected a new ZIP path")
    destination = parent / output.name
    require(not os.path.lexists(destination), "expected an absent output ZIP path")

    installer, verify = pinned_installer(revision)
    target, executable = verify.native()
    raw = verify.read_regular(runtime, verify.LIMIT)
    require(hmac.compare_digest(sha256(raw), expected_sha),
            "archive does not match the trusted SHA-256")
    files = verify.archive_members(raw, executable)
    verify.validate(files, revision, target, executable)
    require(raw == verify.canonical_archive(files, executable),
            "archive is not in canonical runtime format")

    guide = instructions(revision, target, expected_sha)
    metadata = {
        "schema": SCHEMA,
        "revision": revision,
        "target": target,
        "runtime_sha256": expected_sha,
        "installer_sha256": sha256(installer),
        "instructions_sha256": sha256(guide),
    }
    manifest = (json.dumps(metadata, sort_keys=True, separators=(",", ":"), ensure_ascii=True) + "\n").encode("ascii")
    payload = {
        "INSTALL.txt": guide,
        "KIT.json": manifest,
        INSTALLER_NAME: installer,
        "runtime.tar": raw,
    }
    with tempfile.TemporaryDirectory(prefix=".p01-recipient-kit-", dir=parent) as temporary:
        staged = Path(temporary) / "kit.zip"
        canonical_zip(staged, payload)
        content = verify.read_regular(staged, KIT_LIMIT)
        kit_hash = sha256(content)
        # Exclusive publication even if another writer races this command.
        # Fail closed when the caller's filesystem does not support hard links.
        os.link(staged, destination)
    return metadata | {"kit_sha256": kit_hash, "kit_size": len(content)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("runtime", type=Path)
    parser.add_argument("--expect-sha256", required=True, help="trusted digest of the inner runtime archive")
    parser.add_argument("--expect-revision", required=True, help="full locally available trusted Git commit")
    parser.add_argument("--output", required=True, type=Path, help="new ZIP path under an existing directory")
    args = parser.parse_args()
    try:
        result = build(args.runtime, args.expect_sha256, args.expect_revision, args.output)
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError,
            tarfile.TarError, zipfile.LargeZipFile, zipfile.BadZipFile) as error:
        parser.exit(1, f"P01 recipient kit failed: {error}\n")
    print(json.dumps(result, sort_keys=True, separators=(",", ":")))


if __name__ == "__main__":
    sys.dont_write_bytecode = True
    main()
