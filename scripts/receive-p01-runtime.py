#!/usr/bin/env python3
"""Verify, smoke-test, then install a trusted native P01 recipient kit offline.

Requires Python and both trusted local companions (the unpacker and installer),
not a checkout, Rust, Cargo or Git. Inspection runs no kit member. Receiving
uses the trusted local installer and runs only a disposable verified runtime.
Obtain the expected digest and revision from a separately trusted channel.
A successful receipt is not a signature, publication or clinical qualification.
"""

import argparse
import hashlib
import hmac
import importlib.util
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import sys
import tarfile
import tempfile
from types import SimpleNamespace


def require(condition, message):
    if not condition:
        raise ValueError(message)


def sibling_tool(label, name):
    spec = importlib.util.spec_from_file_location(label, Path(__file__).with_name(name))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def load_unpacker():
    return sibling_tool("_p01_recipient_kit", "unpack-p01-recipient-kit.py")


def select_native_evidence(path, digest, revision):
    require(re.fullmatch(r"[0-9a-f]{64}", digest), "expected an evidence SHA-256 in lowercase hex")
    limit = 64 * 1024
    require(stat.S_ISREG(path.lstat().st_mode), "candidate evidence must be a regular file")
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0)
    flags |= getattr(os, "O_BINARY", 0)
    with os.fdopen(os.open(path, flags), "rb") as f:
        observed = os.fstat(f.fileno())
        require(stat.S_ISREG(observed.st_mode) and 0 < observed.st_size <= limit,
                "candidate evidence size is outside bounds")
        raw = f.read(limit + 1)
    require(len(raw) == observed.st_size, "candidate evidence size changed while reading")
    require(hmac.compare_digest(hashlib.sha256(raw).hexdigest(), digest), "candidate evidence SHA-256 mismatch")
    tool = sibling_tool("_p01_candidate_evidence", "assemble-p01-candidate-evidence.py")
    matrix = tool.validate_matrix(raw, revision)
    native = load_unpacker().native_target()
    for entry in matrix["targets"]:
        if entry["target"] == native:
            return entry
    raise ValueError(f"no candidate evidence for the native target {native}")


def ensure_absent(path):
    try:
        path.lstat()
    except FileNotFoundError:
        return
    raise FileExistsError("output must be a new directory")


def executable_name(target):
    return "simumonde-medical.exe" if target.endswith("-windows-msvc") else "simumonde-medical"


def installed_executable_digest(directory, target):
    require(stat.S_ISDIR(directory.lstat().st_mode), "installation is not a real directory")
    path = directory / executable_name(target)
    require(stat.S_ISREG(path.lstat().st_mode), "installed executable must be a regular file")
    flags = (os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0)
             | getattr(os, "O_BINARY", 0))
    limit = 32 * 1024 * 1024
    with os.fdopen(os.open(path, flags), "rb") as f:
        info = os.fstat(f.fileno())
        require(stat.S_ISREG(info.st_mode) and 0 < info.st_size <= limit,
                "installed executable size is outside bounds")
        raw = f.read(limit + 1)
    require(len(raw) == info.st_size, "installed executable size changed during inspection")
    return hashlib.sha256(raw).hexdigest()


def executable_digest(runtime, target):
    # The outer ZIP already bounds this byte string and fixes its digest.
    # Inspect only the four ordinary USTAR headers, without extracting files
    # or letting extension metadata expand the parser's work.
    program = executable_name(target)
    missing = {"README.txt", "RUNTIME.json", "SHA256SUMS", program}
    executable = None
    offset = 0
    for _ in range(4):
        begin = offset + tarfile.BLOCKSIZE
        require(begin <= len(runtime), "incomplete runtime header")
        header = runtime[offset:begin]
        require(header[156:157] == tarfile.REGTYPE and header[257:265] == b"ustar\x0000",
                "expected ordinary USTAR runtime members")
        member = tarfile.TarInfo.frombuf(header, encoding="ascii", errors="strict")
        end = begin + member.size
        require(member.name in missing and 0 < member.size and end <= len(runtime),
                "unknown, duplicate or unbounded runtime member")
        missing.remove(member.name)
        if member.name == program:
            executable = hashlib.sha256(memoryview(runtime)[begin:end]).hexdigest()
        offset = begin + ((member.size + 511) // 512) * 512
    require(executable is not None, "missing runtime executable member")
    return executable


def inspect(archive, digest, revision, expected=None, *, installer_pin=None):
    """Verify both layers in memory. An archive cannot supply executable Python."""
    kit = load_unpacker()
    manifest, files = kit.verify_kit(archive, digest, revision)
    runtime_digest = manifest["runtime_sha256"]
    if expected is not None:
        require(digest == expected["kit_sha256"] and manifest["target"] == expected["target"]
                and runtime_digest == expected["runtime_sha256"],
                "native kit disagrees with pinned candidate evidence")
    if installer_pin is not None:
        require(re.fullmatch(r"[a-f0-9]{64}", installer_pin),
                "expected an installer SHA-256 in lowercase hex")
        require(hmac.compare_digest(manifest["installer_sha256"], installer_pin),
                "kit installer disagrees with independently pinned installer")
    installer_name = "install-p01-runtime.py"
    local = Path(__file__).with_name(installer_name)
    require(stat.S_ISREG(local.lstat().st_mode) and local.stat().st_size <= 64 * 1024,
            "trusted local installer must be a bounded regular file")
    with local.open("rb") as stream:
        trusted_code = stream.read(64 * 1024 + 1)
    require(hmac.compare_digest(trusted_code, files[installer_name]),
            "kit installer differs from the trusted local installer")
    # Compile only the already verified, independently obtained local bytes.
    namespace = {"__name__": "_p01_verified_runtime_installer", "__file__": str(local)}
    exec(compile(trusted_code, str(local), "exec"), namespace)
    installer = SimpleNamespace(**namespace)
    target, program = installer.native()
    require(target == manifest["target"], "runtime target disagrees with the verified kit")
    runtime, members = installer.verified_bytes(files["runtime.tar"], runtime_digest, revision,
                                                target, program)
    if expected is not None:
        require(hmac.compare_digest(runtime["executable_sha256"], expected["binary_sha256"]),
                "archive executable disagrees with pinned candidate evidence")
    report = {
        "schema": "simumonde-p01-recipient-inspection-v1",
        "scope": "fictional-runtime-qualification",
        "revision": revision,
        "target": target,
        "kit_sha256": digest,
        "runtime_sha256": runtime_digest,
        "binary_sha256": runtime["executable_sha256"],
        "installed": False,
        "executed": False,
    }
    return report, installer, program, members


def receive(archive, directory, digest, revision, expected=None, *, installer_pin=None):
    # Keep path lookup, execution and output in order. Never execute embedded
    # bytes until the complete outer archive and all member digests pass.
    directory = directory.absolute()
    ensure_absent(directory)
    kit = load_unpacker()
    manifest, files = kit.verify_kit(archive, digest, revision)
    runtime_digest = manifest["runtime_sha256"]
    if installer_pin is not None:
        require(re.fullmatch(r"[a-f0-9]{64}", installer_pin),
                "expected an installer SHA-256 in lowercase hex")
        require(hmac.compare_digest(manifest["installer_sha256"], installer_pin),
                "kit installer disagrees with independently pinned installer")
    target = manifest["target"]
    binary_digest = executable_digest(files["runtime.tar"], target)
    if expected is not None:
        require(target == expected["target"] and runtime_digest == expected["runtime_sha256"],
                "native kit disagrees with pinned candidate evidence")
        require(hmac.compare_digest(binary_digest, expected["binary_sha256"]),
                "archive executable disagrees with pinned candidate evidence")
    trust = ("--expect-sha256", runtime_digest, "--expect-revision", revision)

    with tempfile.TemporaryDirectory(prefix="simumonde-p01-receive-") as root:
        work = Path(root)
        contents = work / "kit"
        kit.write_members(contents, files)
        installer = contents / "install-p01-runtime.py"
        runtime = contents / "runtime.tar"
        trial = work / "trial"

        def run(*args):
            result = subprocess.run(
                [sys.executable, "-I", installer, *args], cwd=work,
                stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=60, check=False,
            )
            if result.returncode:
                error = result.stderr.decode("utf-8", errors="replace").strip()
                raise ValueError(error or "the trusted native installer failed")
            row = json.loads(result.stdout)
            require(isinstance(row, dict), "expected an installer receipt")
            require(
                row.get("revision") == revision
                and row.get("archive_sha256") == runtime_digest
                and row.get("target") == manifest["target"]
                and row.get("intended_use") == "fictional-simulation",
                "installer receipt disagrees with the verified kit",
            )
            return row

        staged = run("install", runtime, "--install-dir", trial, *trust)
        require(staged.get("installed") is True and staged.get("executed") is False,
                "disposable installation did not complete as expected")
        require(staged.get("executable_sha256") == binary_digest
                and hmac.compare_digest(installed_executable_digest(trial, target), binary_digest),
                "disposable executable disagrees with archived bytes")
        proof = run("smoke", "--install-dir", trial, *trust)
        require(
            proof.get("executed") is True
            and proof.get("executable_sha256") == staged.get("executable_sha256")
            and proof.get("calculated_signed_nmol") == [0, 4, -4]
            and proof.get("exact_restart_suffix_steps") == [1, 2],
            "disposable runtime did not pass the fictional simulation and exact restarts",
        )

        # The user-chosen destination is not touched until the smoke check
        # passes. The installer enforces exclusive creation again.
        final = run("install", runtime, "--install-dir", directory, *trust)

    require(final == staged
            and hmac.compare_digest(installed_executable_digest(directory, target), binary_digest),
            "final installation disagrees with the smoke-tested payload")
    return {
        "schema": "simumonde-p01-recipient-receipt-v1",
        "revision": revision,
        "target": manifest["target"],
        "kit_sha256": digest,
        "runtime_sha256": runtime_digest,
        "binary_sha256": final["executable_sha256"],
        "accepted": True,
        "installed": True,
        "calculated_signed_nmol": proof["calculated_signed_nmol"],
        "exact_restart_suffix_steps": proof["exact_restart_suffix_steps"],
        "scope": "fictional-runtime-qualification",
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--install-dir", type=Path)
    mode.add_argument("--inspect-only", action="store_true", help="authenticate without installing or running")
    trust = parser.add_mutually_exclusive_group(required=True)
    trust.add_argument("--expect-sha256", help="trusted digest of the specific native ZIP")
    trust.add_argument("--candidate-evidence", type=Path, help="Local matrix of exact same-revision receipts")
    parser.add_argument("--expect-evidence-sha256", help="detached digest of the matrix from a trusted source")
    parser.add_argument("--expect-revision", required=True)
    parser.add_argument("--expect-installer-sha256",
                        help="independently trusted digest of the exact embedded installer")
    args = parser.parse_args()
    if bool(args.candidate_evidence) != bool(args.expect_evidence_sha256):
        parser.error("--candidate-evidence and --expect-evidence-sha256 must be used together")
    try:
        expected = None
        digest = args.expect_sha256
        if args.candidate_evidence:
            expected = select_native_evidence(args.candidate_evidence, args.expect_evidence_sha256,
                                              args.expect_revision)
            digest = expected["kit_sha256"]
        options = {"installer_pin": args.expect_installer_sha256}
        if args.inspect_only:
            result = inspect(args.archive, digest, args.expect_revision, expected, **options)[0]
        else:
            result = receive(args.archive, args.install_dir, digest, args.expect_revision, expected, **options)
        if expected is not None:
            result["candidate_evidence_sha256"] = args.expect_evidence_sha256
    except (OSError, ValueError, KeyError, TypeError, tarfile.TarError, subprocess.SubprocessError) as error:
        parser.exit(1, f"P01 recipient acceptance failed: {error}\n")
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    sys.dont_write_bytecode = True
    main()
