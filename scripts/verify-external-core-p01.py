#!/usr/bin/env python3
"""Verify the composition of two exact isolated SDKs by a fictional native host."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import tempfile

SCRIPTS = Path(__file__).resolve().parent
REPO = SCRIPTS.parent
FIXTURE = "fixtures/external-core-p01"
HOST_FILES = ("Cargo.toml", "Cargo.lock", "src/main.rs", "src/adapter.rs")
NAMES = ("external-p01-demo", "simumonde-core", "simumonde-medical")


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def stage(work, revision):
    sdk_dir = work / "sdk"
    sdk_dir.mkdir()
    core = runpy.run_path(str(SCRIPTS / "package-native-core-sdk.py"))
    core_consumer = runpy.run_path(str(SCRIPTS / "verify-external-core-consumer.py"))
    med = runpy.run_path(str(SCRIPTS / "package-native-medical-sdk.py"))
    core_meta = core["export"](revision, work / "published-core")
    core_archive = Path(core_meta["archive"])
    core_data = core["regular"](core_archive, core["LIMIT"])
    with tempfile.TemporaryDirectory(dir=work) as intermediate:
        _, source = core["collect"](revision, Path(intermediate))
    canonical, core_files = core["canonical_archive"](source)
    require(core_data == canonical and core_meta["revision"] == revision
            and core_meta["sha256"] == hashlib.sha256(core_data).hexdigest(),
            "core SDK bytes differ from the requested tree")
    core["write_staged"](sdk_dir / "core", core_consumer["verified_sdk_files"](
        core_data, {"sha256": core_meta["sha256"], "bytes": len(core_data),
                    "members": sorted(core_files)}, core["PORTABLE_SOURCE"]))
    med_meta = med["export"](revision, work / "published-medical")
    med_archive = work / "published-medical" / med_meta["archive"]
    med_data = med["read_regular"](med_archive, med["ARCHIVE_LIMIT"])
    medical_files, _ = med["package_files"](revision)
    require(med_data == med["canonical_archive"](medical_files)
            and med_meta["revision"] == revision
            and med_meta["sha256"] == hashlib.sha256(med_data).hexdigest(),
            "medical SDK bytes differ from the requested tree")
    med["extract_exact"](med_data, medical_files, sdk_dir / "medical")
    host = work / "external"
    for relative in HOST_FILES:
        committed_path = f"{FIXTURE}/{relative}"
        listing = subprocess.check_output(
            ("git", "ls-tree", revision, "--", committed_path), cwd=REPO, timeout=15)
        require(listing.startswith(b"100644 blob "), "fixture source is not a regular Git blob")
        data = subprocess.check_output(("git", "show", f"{revision}:{committed_path}"),
                                       cwd=REPO, timeout=15)
        require(0 < len(data) <= 64 * 1024, "fixture file is missing or oversized")
        target = host / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
    return (core_meta["sha256"], med_meta["sha256"])


def verify_graph(metadata, work):
    packages = {p["name"]: p for p in metadata["packages"]}
    graph = metadata["resolve"]
    nodes = {n["id"]: n for n in graph["nodes"]}
    require(len(packages) == len(nodes) == len(metadata["packages"]) == 3
            and set(packages) == set(NAMES), "external build must have exactly three packages")
    ids = {name: package["id"] for name, package in packages.items()}
    demo, core, med = (ids[name] for name in NAMES)
    expected_manifests = (work / "external", work / "sdk" / "core", work / "sdk" / "medical")
    require(set(ids.values()) == set(nodes) and graph["root"] == demo
            and metadata["workspace_members"] == [demo], "wrong composed workspace")
    for name, library in zip(NAMES, expected_manifests):
        package, node = packages[name], nodes[ids[name]]
        require(package["source"] is None and not node["features"]
                and Path(package["manifest_path"]).resolve() == (library / "Cargo.toml").resolve(),
                "unexpected source path or feature in resolved composed workspace")
    require(set(nodes[demo]["dependencies"]) == {core, med}
            and len(nodes[demo]["deps"]) == 2, "host does not directly consume both SDKs")
    require(all(dep["dep_kinds"] == [{"kind": None, "target": None}] for dep in nodes[demo]["deps"]),
            "host dependencies must be direct, unconditional normal dependencies")
    for leaf in (core, med):
        require(not nodes[leaf]["dependencies"] and not nodes[leaf]["deps"],
                "the libraries must remain independent dependency-free leaves")


def run_cases(binary, directory):
    direct, split, late = (directory / f"{name} with spaces.bin" for name in ("direct", "split", "late"))
    env = {key: value for key, value in os.environ.items()
           if not key.upper().startswith(("CARGO", "RUST"))}
    env["PATH"] = str(directory / "no-tools")

    def invoke(verb, path, *extra, rejection=None):
        result = subprocess.run((binary, verb, path, *map(str, extra)), cwd=directory,
                                env=env, capture_output=True, timeout=30, check=False)
        if rejection is not None:
            require(result.returncode != 0 and not result.stdout and rejection in result.stderr,
                    f"transaction did not reject for the expected reason: {result.stderr[:300]!r}")
            return None
        require(result.returncode == 0, f"{verb} failed: {result.stderr[:300]!r}")
        record = json.loads(result.stdout)
        require(record["schema"] == "p01-core-integration-v1"
                and record["model_ms"] == record["ticks"] * 1000
                and len(bytes.fromhex(record["checkpoint_hex"])) == 144,
                "model state is not bound to the committed core clock")
        return record

    a, b = invoke("init", direct), invoke("init", split)
    require(a["checkpoint_hex"] == b["checkpoint_hex"] and a["ticks"] == b["ticks"] == 0,
            "initial states differ")
    full = invoke("advance", direct, "p01-integration-full", 0, 4000)
    first = invoke("advance", split, "p01-integration-first", 0, 2000)
    saved = split.read_bytes()
    receipt = invoke("advance", split, "p01-integration-first", 0, 2000)
    require(receipt["replayed"] is True and first["replayed"] is False
            and receipt["checkpoint_hex"] == first["checkpoint_hex"] and split.read_bytes() == saved,
            "replayed receipt changed owner state")
    paused = invoke("pause", split, "p01-integration-paused", 1)
    require(paused["ticks"] == 2 and paused["checkpoint_hex"] == first["checkpoint_hex"],
            "pause advanced the module")
    second = invoke("advance", split, "p01-integration-second", 2, 2000)
    settled = split.read_bytes()
    check = invoke("status", split)
    require(check["checkpoint_hex"] == second["checkpoint_hex"] == full["checkpoint_hex"]
            and full["ticks"] == second["ticks"] == check["ticks"] == 4 and split.read_bytes() == settled,
            "reopen changed model state or differed from four continuous ticks")
    invoke("init", late)
    old = invoke("advance", late, "p01-integration-prime", 0, 3000)
    require(old["ticks"] == 3 and old["revision"] == 1, "late failure setup must reach the third tick")
    frozen = late.read_bytes()
    invoke("advance", late, "p01-integration-late-failure", 1, 2000,
           rejection=b"unsupported inert scheduler tick")
    after = invoke("status", late)
    require(after == (old | {"replayed": None}) and late.read_bytes() == frozen,
            "a rejected later tick left an earlier tick or a receipt committed")
    return {"ticks": [0, 2, 2, 4], "restart_exact": True, "receipt_replayed_without_mutation": True,
            "late_batch_rollback": True,
            "model_sha256": hashlib.sha256(bytes.fromhex(full["checkpoint_hex"])).hexdigest()}


def prove(revision, cargo, rustc):
    with tempfile.TemporaryDirectory(prefix="simumonde-p01-external-") as directory:
        work = Path(directory)
        hashes = stage(work, revision)
        target = work / "target"
        env = {k: v for k, v in os.environ.items() if not k.upper().startswith(("CARGO", "RUST"))}
        env |= {"CARGO_HOME": str(work / "cargo-home"), "CARGO_TARGET_DIR": str(target),
                "CARGO_NET_OFFLINE": "true", "RUSTC": str(rustc)}
        demo = work / "external"
        def execute(*args):
            return subprocess.check_output(args, cwd=demo, env=env, timeout=160)
        host = next(line[6:] for line in execute(rustc, "-Vv").decode("ascii").splitlines()
                    if line.startswith("host: "))
        lockfile = demo / "Cargo.lock"
        lock = lockfile.read_bytes()
        metadata = json.loads(execute(cargo, "metadata", "--locked", "--offline", "--format-version", "1"))
        verify_graph(metadata, work)
        execute(cargo, "test", "--locked", "--offline", "--target", host)
        execute(cargo, "build", "--locked", "--offline", "--target", host, "--bin", NAMES[0])
        require(lockfile.read_bytes() == lock, "offline build rewrote the frozen host lockfile")
        suffix = ".exe" if os.name == "nt" else ""
        runtime = work / "runtime"
        runtime.mkdir()
        executable = runtime / (NAMES[0] + suffix)
        shutil.copy2(target / host / "debug" / executable.name, executable)
        for directory in ("sdk", "external", "target", "cargo-home", "published-core", "published-medical"):
            shutil.rmtree(work / directory)
        proof = run_cases(executable, runtime)
        return {"schema": "simumonde-p01-external-integration-evidence-v1",
                "scope": "fictional-runtime-qualification", "target": host, "revision": revision,
                "core_sdk_sha256": hashes[0], "p01_sdk_sha256": hashes[1],
                "independent_leaves": True, **proof}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--revision", required=True, help="trusted full checkout SHA")
    parser.add_argument("--cargo", required=True, type=Path)
    parser.add_argument("--rustc", required=True, type=Path)
    args = parser.parse_args()
    print(json.dumps(prove(args.revision, args.cargo.resolve(strict=True),
                           args.rustc.resolve(strict=True)), sort_keys=True))


if __name__ == "__main__":
    main()
