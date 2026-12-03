#!/usr/bin/env python3
"""Verify exactly the core scenario bundle and use its extracted native executable."""
import argparse
from filecmp import cmp
import hashlib
import json
import os
import platform
import re
from pathlib import Path
import runpy
import subprocess
import tarfile
import tempfile
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def digest(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def native_target(target, system=None, machine=None):
    """Match the actual local OS and CPU. No emulator or cross-target path."""
    system = platform.system() if system is None else system
    machine = platform.machine() if machine is None else machine
    arch = {
        "amd64": "x86_64", "x86_64": "x86_64",
        "arm64": "aarch64", "aarch64": "aarch64",
        "riscv64": "riscv64gc", "loongarch64": "loongarch64",
        "ppc64le": "powerpc64le", "powerpc64le": "powerpc64le", "s390x": "s390x",
    }.get(machine.lower())
    suffix = {"Linux": r"unknown-linux-(?:gnu|musl)", "Darwin": "apple-darwin",
              "Windows": "pc-windows-msvc"}.get(system)
    if (arch is None or suffix is None
            or (system != "Linux" and arch not in {"x86_64", "aarch64"})
            or not re.fullmatch(f"{arch}-{suffix}", target)):
        raise ValueError("bundle target differs from the native operating system or architecture")
    return system, arch


def executable_header(path, target):
    """Check only a bounded native executable header before launching this bundle."""
    system, arch = native_target(target)
    require(path.is_file() and not path.is_symlink(), "scenario binary must be a regular file")
    with path.open("rb") as source:
        header = source.read(64)
        require(len(header) == 64, "truncated scenario executable header")
        if system == "Linux":
            elf = runpy.run_path(str(HERE / "export-native-headless.py"))["ELF_TARGETS"]
            cpu_class, data, cpu = elf[arch]
            order = {1: "little", 2: "big"}[data]
            require(header[:4] == b"\x7fELF" and header[4:7] == bytes((cpu_class, data, 1))
                    and int.from_bytes(header[16:18], order) in {2, 3}
                    and int.from_bytes(header[18:20], order) == cpu,
                    "scenario executable does not match the native ELF target")
        elif system == "Darwin":
            cpu = {"x86_64": 0x01000007, "aarch64": 0x0100000C}[arch]
            require(header[:4] == b"\xcf\xfa\xed\xfe"
                    and int.from_bytes(header[4:8], "little") == cpu
                    and int.from_bytes(header[12:16], "little") == 2,
                    "scenario executable does not match the native Mach-O target")
        else:
            offset = int.from_bytes(header[60:64], "little")
            require(header[:2] == b"MZ" and 64 <= offset <= 1024 * 1024,
                    "invalid Windows scenario executable header offset")
            source.seek(offset)
            pe = source.read(26)
            cpu = {"x86_64": 0x8664, "aarch64": 0xAA64}[arch]
            flags = int.from_bytes(pe[22:24], "little")
            require(len(pe) == 26 and pe[:4] == b"PE\0\0"
                    and int.from_bytes(pe[4:6], "little") == cpu
                    and int.from_bytes(pe[20:22], "little") >= 112
                    and flags & 0x0002 and not flags & 0x2000 and pe[24:26] == b"\x0b\x02",
                    "scenario executable does not match the native PE32+ target")


def build_core(args, root):
    """Build only the deployable core target, then audit what Cargo actually resolved."""
    tools = runpy.run_path(str(HERE / "export-native-headless.py"))
    selection = tools["SELECTIONS"]["core"]
    target, toolchain = tools["rust_toolchain"]()
    native_target(target)
    if args.target is not None and args.target != target:
        raise ValueError("the isolated build must use the native Rust target")
    target_dir = root / "isolated-cargo-target"
    target_dir.mkdir()
    env = os.environ | {"CARGO_TARGET_DIR": str(target_dir), "CARGO_NET_OFFLINE": "true"}
    flags = ["--locked", "--offline", "-p", selection.crate, "--no-default-features",
             "--target", target]
    crates = tools["verify_tree"](selection, [*flags, "--edges", "normal,build"], env)
    binary, identity, kinds = tools["selected_binary"](selection, flags, env, target_dir, target)
    inventory = tools["cargo_inventory"](selection, target, env, identity, kinds)
    require(crates == ["simumonde-core"] and len(inventory) == 1
            and inventory[0]["name"] == "simumonde-core" and inventory[0]["features"] == []
            and inventory[0]["dependencies"] == [],
            "the core-only resolved package and feature graph is not isolated")
    return SimpleNamespace(bin_dir=binary.parent, target=target), {
        "target": target, "toolchain": toolchain, "inventory": inventory,
        "binaries": [binary.name], "fresh_target": True, "offline": True,
    }


def verify(args, root):
    native_target(args.target)
    tools = runpy.run_path(str(HERE / "package-native-core-scenario.py"))
    package = tools["package"]
    binary_name = tools["executable_name"](args.target)
    executable_header(args.bin_dir / binary_name, args.target)
    archive = package(args.bin_dir, root / "one", args.target)
    duplicate = package(args.bin_dir, root / "two", args.target)
    sha = digest(archive)
    sidecar = archive.with_suffix(".tar.sha256")
    checksum = f"{sha}  {archive.name}\n".encode("ascii")
    require(sidecar.read_bytes() == checksum == duplicate.with_suffix(".tar.sha256").read_bytes()
            and cmp(archive, duplicate, shallow=False), "bundle or checksum was not reproducible")
    try:
        package(args.bin_dir, archive.parent, args.target)
    except FileExistsError:
        pass
    else:
        raise ValueError("packager overwrote an existing archive")
    require(digest(archive) == sha and sidecar.read_bytes() == checksum,
            "refused archive replacement did not preserve bytes")
    # Also refuse an already reserved sidecar, and clean up only the archive
    # created by that failed attempt.
    reserved = root / "reserved"
    reserved.mkdir()
    existing_sidecar = reserved / sidecar.name
    existing_sidecar.write_bytes(b"do not replace")
    try:
        package(args.bin_dir, reserved, args.target)
    except FileExistsError:
        pass
    else:
        raise ValueError("packager overwrote an existing checksum")
    require(existing_sidecar.read_bytes() == b"do not replace"
            and not (reserved / archive.name).exists(), "sidecar conflict left a partial bundle")

    extracted = root / "extracted"
    expected = {"QUICKSTART.md", "plans/smoke.plan", f"bin/{binary_name}"}
    with tarfile.open(archive, "r:") as stream:
        members = stream.getmembers()
        require(len(members) == len(expected) + 1
                and {member.name for member in members} == expected | {"SHA256SUMS"}
                and all(member.isfile() for member in members),
                "archive contains missing or unexpected members")
        stream.extractall(extracted, filter="data")
    sums = {}
    for line in (extracted / "SHA256SUMS").read_text(encoding="ascii").splitlines():
        checksum_value, name = line.split("  ", 1)
        require(name not in sums, "duplicate member checksum")
        sums[name] = checksum_value
    require(sums.keys() == expected and all(digest(extracted / name) == sums[name] for name in expected),
            "extracted file checksum mismatch")

    cli = extracted / "bin" / binary_name
    executable_header(cli, args.target)
    trial = root / "durable scenario file"
    snapshot = root / "causal snapshot"
    verification = root / "second causal snapshot"

    def run(*values):
        return json.loads(subprocess.check_output([cli, *values], cwd=extracted, timeout=8))

    initial = run("init", trial, "50", "1", "plans/smoke.plan")
    require(initial["tick"] == 0 and initial["plan_length"] == 3, "packaged plan did not initialize")
    created = trial.read_bytes()
    reinit = subprocess.run([cli, "init", trial, "50", "1", "plans/smoke.plan"],
                            cwd=extracted, capture_output=True, timeout=8)
    require(reinit.returncode != 0 and not reinit.stdout and trial.read_bytes() == created,
            "extracted scenario initializer did not enforce no-clobber publication")
    first = run("advance", trial, "core-bundle-first-01", "125")
    second = run("advance", trial, "core-bundle-second-01", "75")
    final = second["result"]["state"]
    require(first["result"]["state"]["debt_ms"] == 25
            and final["tick"] == 4 and final["registers"] == ["8", "69", "0", "0"],
            "extracted scenario time, debt or registers differ")
    live = trial.read_bytes()
    replayed = run("advance", trial, "core-bundle-first-01", "125")
    conflict = subprocess.run([cli, "advance", trial, "core-bundle-first-01", "150"],
                              cwd=extracted, capture_output=True, timeout=8)
    require(replayed == {"outcome": "replayed", "result": first["result"]}
            and conflict.returncode != 0 and not conflict.stdout and run("status", trial) == final
            and trial.read_bytes() == live, "receipt replay changed or failed to reproduce the original")
    exported = run("export-causal", trial, snapshot, "873")
    run("export-causal", trial, verification, "873")
    require(exported == {"stream": 873, "events": 4}
            and cmp(snapshot, verification, shallow=False), "causal export is not reproducible")
    expected_events = first["result"]["events"] + second["result"]["events"]
    require(run("replay-causal", snapshot) == expected_events
            and run("replay-causal", snapshot, "draw") == [event for event in expected_events if event["op"] == "draw"]
            and run("verify-causal", trial, snapshot) == {"verified": True, **exported},
            "extracted causal replay or verification differs")
    snapshot_bytes = snapshot.read_bytes()
    denied = subprocess.run([cli, "export-causal", trial, snapshot, "1"],
                            cwd=extracted, capture_output=True, timeout=8)
    require(denied.returncode != 0 and not denied.stdout and snapshot.read_bytes() == snapshot_bytes
            and trial.read_bytes() == live, "export replaced existing state or causal artifact")
    trial.unlink()
    require(run("replay-causal", snapshot) == expected_events,
            "exported trace needs its original checkpoint to replay")
    return {"archive": archive.name, "sha256": sha, "tick": final["tick"],
            "registers": final["registers"], "causal_events": exported["events"],
            "target": args.target, "reproducibility": "same-executable deterministic archive"}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    inputs = parser.add_mutually_exclusive_group(required=True)
    inputs.add_argument("--bin-dir", type=Path, help="verify an independently built bundle input")
    inputs.add_argument("--build", action="store_true", help="audit and build the actual offline core-only profile")
    parser.add_argument("--target", help="native target; with --build defaults to the pinned Rust host")
    args = parser.parse_args()
    if args.bin_dir is not None and args.target is None:
        parser.error("--bin-dir requires the target of the supplied binary")
    try:
        with tempfile.TemporaryDirectory(prefix="simumonde-core-scenario-bundle-") as directory:
            root = Path(directory)
            if args.build:
                inputs, proof = build_core(args, root)
                result = verify(inputs, root) | {"isolated_build": proof}
            else:
                result = verify(args, root)
    except (OSError, ValueError, KeyError, tarfile.TarError, subprocess.SubprocessError) as error:
        parser.exit(1, f"core scenario bundle verification failed: {error}\n")
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
