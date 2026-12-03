#!/usr/bin/env python3
"""Verify exactly the core scenario bundle and use its extracted native executable."""
import argparse
from filecmp import cmp
import hashlib
import json
import os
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


def build_core(args, root):
    """Build only the deployable core target, then audit what Cargo actually resolved."""
    tools = runpy.run_path(str(HERE / "export-native-headless.py"))
    selection = tools["SELECTIONS"]["core"]
    target, toolchain = tools["build_toolchain"]()
    if args.target != target:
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
        "binaries": [selection.executable], "fresh_target": True, "offline": True,
    }


def verify(args, root):
    tools = runpy.run_path(str(HERE / "package-native-core-scenario.py"))
    package = tools["package"]
    binary_name = tools["executable_name"](args.target)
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
        require({member.name for member in stream.getmembers()} == expected | {"SHA256SUMS"}
                and all(member.isfile() for member in stream.getmembers()),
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
    trial = root / "durable scenario file"
    snapshot = root / "causal snapshot"
    verification = root / "second causal snapshot"

    def run(*values):
        return json.loads(subprocess.check_output([cli, *values], cwd=extracted, timeout=8))

    initial = run("init", trial, "50", "1", "plans/smoke.plan")
    require(initial["tick"] == 0 and initial["plan_length"] == 3, "packaged plan did not initialize")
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
            "registers": final["registers"], "causal_events": exported["events"]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    inputs = parser.add_mutually_exclusive_group(required=True)
    inputs.add_argument("--bin-dir", type=Path, help="verify an independently built bundle input")
    inputs.add_argument("--build", action="store_true", help="audit and build the actual offline core-only profile")
    parser.add_argument("--target", required=True)
    args = parser.parse_args()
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
