#!/usr/bin/env python3
"""Verify a pinned archive for the fictional P01 and neutral-core host."""

import argparse
import hashlib
import importlib.util
import io
import json
import os
from pathlib import Path
import platform
import re
import runpy
import stat
import subprocess
import sys
import tempfile
import zipfile


TARGETS = {
    "x86_64-unknown-linux-gnu": "external-p01-demo",
    "aarch64-apple-darwin": "external-p01-demo",
    "x86_64-pc-windows-msvc": "external-p01-demo.exe",
}
LIMIT = 16 * 1024 * 1024
META_LIMIT = 8192
STAMP = (1980, 1, 1, 0, 0, 0)
PUBLICATION = "not-authorized-by-this-record"
TOP_TRUE = ("independent_leaves", "late_batch_rollback", "receipt_replayed_without_mutation",
            "restart_exact")
AUTHORED_TRUE = ("branch_final_differs", "branch_prefix_equal", "exact_restart",
                 "late_overrun_atomic", "source_file_deleted_before_execution")
FIELDS = {"authored", "compiler", "core_sdk_sha256", "host_binary_sha256", "model_sha256",
          "p01_sdk_sha256", "publication_status", "revision", "schema", "scope", "target",
          "ticks", *TOP_TRUE}


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def canonical(record):
    return (json.dumps(record, sort_keys=True, separators=(",", ":"), ensure_ascii=True,
                       allow_nan=False) + "\n").encode("ascii")


def hex_digest(value, pattern=r"[a-f0-9]{64}"):
    return isinstance(value, str) and re.fullmatch(pattern, value) is not None


def read_archive(path):
    before = path.lstat()
    require(stat.S_ISREG(before.st_mode), "archive must be a regular file")
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_BINARY", 0)
    flags |= getattr(os, "O_NONBLOCK", 0)
    with os.fdopen(os.open(path, flags), "rb") as source:
        after = os.fstat(source.fileno())
        same_file = os.path.samestat(before, after)
        if os.name == "nt" and not after.st_ino:
            # When a descriptor has no index, check the still-named entry.
            # The separately pinned hash remains the trust decision on the bytes.
            current = path.lstat()
            same_file = (stat.S_ISREG(current.st_mode) and os.path.samestat(before, current)
                         and before.st_size == current.st_size == after.st_size)
        require(stat.S_ISREG(after.st_mode) and same_file
                and 0 < after.st_size <= LIMIT + 4 * META_LIMIT, "archive identity or size refused")
        raw = source.read(after.st_size + 1)
    require(len(raw) == after.st_size, "archive length changed while reading")
    return raw


def member_spec(name, binary):
    result = zipfile.ZipInfo(name, date_time=STAMP)
    result.create_system = 3
    result.external_attr = (0o100755 if name == binary else 0o100644) << 16
    return result


def zip_bytes(files, binary):
    result = io.BytesIO()
    with zipfile.ZipFile(result, "w", compression=zipfile.ZIP_STORED) as target:
        for name, payload in sorted(files.items()):
            target.writestr(member_spec(name, binary), payload)
    return result.getvalue()


def validate_evidence(raw, binary, revision, target):
    value = json.loads(raw.decode("ascii"))
    require(isinstance(value, dict) and set(value) == FIELDS and canonical(value) == raw,
            "noncanonical evidence or unexpected keys")
    require(value["schema"] == "simumonde-p01-external-integration-evidence-v1"
            and value["scope"] == "fictional-runtime-qualification"
            and value["publication_status"] == PUBLICATION
            and value["revision"] == revision and value["target"] == target,
            "evidence scope, revision or target refused")
    require(isinstance(value["compiler"], str) and re.fullmatch(
        r"rustc [0-9]+\.[0-9]+\.[0-9]+ \([a-f0-9]+ [0-9-]+\)", value["compiler"]),
        "unsupported compiler identity")
    require(all(hex_digest(value[key]) for key in
                ("core_sdk_sha256", "host_binary_sha256", "model_sha256", "p01_sdk_sha256"))
            and value["host_binary_sha256"] == sha(binary), "binary or SDK digest refused")
    require(isinstance(value["ticks"], list) and all(type(tick) is int for tick in value["ticks"])
            and value["ticks"] == [0, 2, 2, 4] and all(value[key] is True for key in TOP_TRUE),
            "expected replay, time and atomicity evidence is absent")
    authored = value["authored"]
    require(isinstance(authored, dict) and set(authored) == {"phases", "model_sha256", *AUTHORED_TRUE}
            and type(authored["phases"]) is int and authored["phases"] == 6
            and hex_digest(authored["model_sha256"])
            and all(authored[key] is True for key in AUTHORED_TRUE), "authored evidence is incomplete")
    return value


def verify(path, expect_sha256, revision, target):
    require(hex_digest(expect_sha256) and hex_digest(revision, r"[a-f0-9]{40}|[a-f0-9]{64}"),
            "expected full lowercase revision and archive SHA-256")
    require(target in TARGETS, "unsupported trusted target")
    raw = read_archive(path)
    require(sha(raw) == expect_sha256, "archive SHA-256 differs from the trusted pin")
    binary = TARGETS[target]
    with zipfile.ZipFile(io.BytesIO(raw)) as archive:
        members = archive.infolist()
        require([entry.filename for entry in members] == sorted(
            ("EXAMPLE.tsv", "HOST-EVIDENCE.json", "README.txt", binary)), "unexpected ZIP members")
        files = {}
        for entry in members:
            name = entry.filename
            ceiling = LIMIT if name == binary else META_LIMIT
            require(entry.compress_type == zipfile.ZIP_STORED
                    and entry.flag_bits == 0
                    and 0 < entry.compress_size == entry.file_size <= ceiling
                    and entry.external_attr == member_spec(name, binary).external_attr,
                    "member metadata or size refused")
            files[name] = archive.read(entry)
    require(zip_bytes(files, binary) == raw, "noncanonical ZIP bytes")
    return validate_evidence(files["HOST-EVIDENCE.json"], files[binary], revision, target), files


def native_target():
    cpu = platform.machine().lower()
    if sys.platform == "linux" and cpu in ("x86_64", "amd64") and platform.libc_ver()[0] == "glibc":
        return "x86_64-unknown-linux-gnu"
    if sys.platform == "darwin" and cpu in ("aarch64", "arm64"):
        return "aarch64-apple-darwin"
    if sys.platform == "win32" and cpu in ("x86_64", "amd64"):
        return "x86_64-pc-windows-msvc"
    return None


def external_linux_abi(evidence, files, max_floor=None):
    """Reuse the trusted recipient parser without loading a member of the ZIP."""
    target = evidence["target"]
    require(target == "x86_64-unknown-linux-gnu" and native_target() == target,
            "GNU libc preflight requires the authorized native Linux target")
    trusted = Path(__file__).resolve().with_name("install-p01-runtime.py")
    require(trusted.is_file(), "trusted sibling install-p01-runtime.py is required for Linux preflight")
    spec = importlib.util.spec_from_file_location("_p01_trusted_runtime_installer", trusted)
    require(spec is not None and spec.loader is not None, "trusted GNU libc checker is unavailable")
    checker = importlib.util.module_from_spec(spec)
    # Do not let the importer create a __pycache__ in a read-only preflight.
    source = spec.loader.get_source(spec.name)
    require(source is not None, "trusted GNU libc checker source is unavailable")
    exec(compile(source, str(trusted), "exec"), checker.__dict__)
    floor, host, sufficient = checker.check_linux_host(files[TARGETS[target]], target)
    result = {"gnu_libc_symbol_floor": floor, "host_gnu_libc": host,
              "host_has_declared_glibc_floor": sufficient, "scope": "gnu-libc-version-requirements-only"}
    if max_floor is not None:
        require(checker.libc_version_key(floor) <= checker.libc_version_key(max_floor),
                "external executable GNU libc floor exceeds the authorized deployment baseline")
        result["maximum_allowed_floor"] = max_floor
    return result


def alternate_runner(binary, env, work, alternate, floor):
    # This helper is part of the trusted receiver, never taken from the ZIP.
    helper = runpy.run_path(str(Path(__file__).with_name("p01-alternate-gnu-userspace.py")))
    source, manifest, expected_sha = alternate
    private = work / "gnu-userspace"
    data = helper["prepare"](source, manifest, expected_sha, private)
    loader = private / helper["NAMES"][0]

    def query(*args):
        result = subprocess.run((loader, *args), cwd=work, env=env, stdin=subprocess.DEVNULL,
                                capture_output=True, timeout=10, check=False)
        require(result.returncode == 0 and not result.stderr and 0 < len(result.stdout) <= META_LIMIT,
                "pinned GNU loader failed preflight")
        return result.stdout

    banner = query("--version").splitlines()[0].decode("ascii")
    version = data["glibc"]
    require(re.search(r" release version " + re.escape(version) + r"\.$", banner),
            "executed loader did not report the pinned GNU libc version")
    require(tuple(map(int, floor.split("."))) <= tuple(map(int, version.split("."))),
            "pinned GNU libc userspace is older than the executable requirement")
    options = ("--inhibit-cache", "--library-path", private)
    members = helper["verified_dependencies"](query(*options, "--list", binary), private)
    evidence = {"glibc": version, "userspace_manifest_sha256": expected_sha,
                "pinned_dependency_names": members, "same_host_kernel": True,
                "full_alternate_operating_system_tested": False, "scope": "verified-gnu-loader-and-fixture-only"}
    return (loader, *options, binary), evidence


def smoke(evidence, files, max_floor=None, alternate=None):
    target = evidence["target"]
    require(native_target() == target, "host does not match the authorized native target")
    require(max_floor is None or target == "x86_64-unknown-linux-gnu",
            "GNU libc baseline is Linux-only")
    abi = external_linux_abi(evidence, files, max_floor) if target == "x86_64-unknown-linux-gnu" else None
    require(alternate is None or abi is not None, "alternate GNU userspace is Linux x86-64 only")
    if abi is not None and alternate is None:
        require(abi["host_has_declared_glibc_floor"],
                "host GNU libc is older than the external executable symbol floor")
    name = TARGETS[target]
    with tempfile.TemporaryDirectory(prefix="simumonde-external-host-recipient-") as directory:
        work = Path(directory)
        binary = work / name
        binary.write_bytes(files[name])
        binary.chmod(0o700)
        require(sha(binary.read_bytes()) == evidence["host_binary_sha256"],
                "staged executable does not match the verified bytes")
        example = work / "six phases.tsv"
        example.write_bytes(files["EXAMPLE.tsv"])
        continuous, split = work / "continuous state.bin", work / "split state.bin"
        sandbox_path = str(work / "no-tools")
        env = {"PATH": sandbox_path, "LC_ALL": "C"}
        if os.name == "nt" and "SystemRoot" in os.environ:
            env["SystemRoot"] = os.environ["SystemRoot"]

        prefix, alternate_evidence = ((binary,), None) if alternate is None else alternate_runner(
            binary, env, work, alternate, abi["gnu_libc_symbol_floor"])

        def invoke(*args, expected_tick):
            result = subprocess.run((*prefix, *map(str, args)), stdin=subprocess.DEVNULL,
                                    capture_output=True, timeout=30, check=False,
                                    cwd=work, env=env)
            require(result.returncode == 0 and not result.stderr and 0 < len(result.stdout) <= META_LIMIT,
                    "native authored smoke failed")
            row = json.loads(result.stdout)
            require(isinstance(row, dict) and row.get("schema") == "p01-core-authored-integration-v1"
                    and type(row.get("ticks")) is int and row["ticks"] == expected_tick
                    and row.get("model_ms") == 1000 * expected_tick and row.get("phases") == 6
                    and hex_digest(row.get("checkpoint_hex"), r"[a-f0-9]{288}"),
                    "unexpected native boundary or state")
            return row

        origins = [invoke("authored-init", state, example, expected_tick=0)
                   for state in (continuous, split)]
        require(origins[0]["checkpoint_hex"] == origins[1]["checkpoint_hex"],
                "independent initial authored states differ")
        example.unlink()
        invoke("authored-advance", continuous, "receiver-full-first", 0, 4000, expected_tick=4)
        end = invoke("authored-advance", continuous, "receiver-full-next", 1, 2000, expected_tick=6)
        first = invoke("authored-advance", split, "receiver-split-first", 0, 2000, expected_tick=2)
        frozen = split.read_bytes()
        repeat = invoke("authored-advance", split, "receiver-split-first", 0, 2000, expected_tick=2)
        require(repeat.get("replayed") is True and first.get("replayed") is False
                and repeat["checkpoint_hex"] == first["checkpoint_hex"] and split.read_bytes() == frozen,
                "replayed receipt changed the checkpoint")
        invoke("authored-advance", split, "receiver-split-middle", 1, 2000, expected_tick=4)
        restarted = invoke("authored-advance", split, "receiver-split-next", 2, 2000, expected_tick=6)
        frozen = split.read_bytes()
        checked = invoke("authored-status", split, expected_tick=6)
        resumed = checked["checkpoint_hex"]
        require(resumed == end["checkpoint_hex"] == restarted["checkpoint_hex"]
                and sha(bytes.fromhex(resumed)) == evidence["authored"]["model_sha256"]
                and split.read_bytes() == frozen, "receiver restart differs from producer evidence")
    return {"executed": True, "receiver_exact_restart": True,
            "receiver_receipt_without_mutation": True, "source_removed_before_run": True,
            "receiver_terminal_model_sha256": evidence["authored"]["model_sha256"],
            "clinical_validation": False} | ({"linux_host_abi": abi} if abi is not None else {}) | (
                {"alternate_gnu_userspace": alternate_evidence} if alternate_evidence is not None else {})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--expect-sha256", required=True)
    parser.add_argument("--expect-revision", required=True)
    parser.add_argument("--expect-target", required=True)
    operation = parser.add_mutually_exclusive_group()
    operation.add_argument("--smoke", action="store_true", help="execute a verified disposable local copy")
    operation.add_argument("--host-abi", action="store_true", help="inspect GNU libc requirements without executing the archive")
    parser.add_argument("--max-glibc-floor", help="reject a binary requiring GNU libc newer than this deployment baseline")
    parser.add_argument("--alternate-gnu-userspace", type=Path,
                        help="local directory of four independently pinned GNU libraries, Linux x86-64 only")
    parser.add_argument("--userspace-manifest", type=Path)
    parser.add_argument("--userspace-manifest-sha256")
    args = parser.parse_args()
    if args.max_glibc_floor is not None and not (args.host_abi or args.smoke):
        parser.error("--max-glibc-floor requires --host-abi or --smoke")
    alternate = (args.alternate_gnu_userspace, args.userspace_manifest, args.userspace_manifest_sha256)
    if any(item is not None for item in alternate):
        if not (all(item is not None for item in alternate) and args.smoke
                and args.expect_target == "x86_64-unknown-linux-gnu"):
            parser.error("alternate GNU userspace requires --smoke, native Linux target and all three pins")
    else:
        alternate = None
    try:
        evidence, files = verify(args.archive, args.expect_sha256, args.expect_revision,
                                 args.expect_target)
        checked = smoke(evidence, files, args.max_glibc_floor, alternate) if args.smoke else {"executed": False}
        if args.host_abi:
            checked["linux_host_abi"] = external_linux_abi(evidence, files, args.max_glibc_floor)
    except (OSError, ValueError, RecursionError, RuntimeError, zipfile.BadZipFile, subprocess.SubprocessError) as error:
        parser.exit(1, f"external P01 host refused: {error}\n")
    sys.stdout.buffer.write(canonical(evidence | {"archive_sha256": args.expect_sha256} | checked))


if __name__ == "__main__":
    main()
