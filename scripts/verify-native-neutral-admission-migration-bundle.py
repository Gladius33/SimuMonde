#!/usr/bin/env python3
"""Qualify the Linux admission migration kit using only exact extracted files."""

import argparse
import json
from pathlib import Path
import runpy
import shutil
import subprocess
import sys
import tarfile
import tempfile

HERE = Path(__file__).resolve().parent
COLUMNS = """activity agentIds employer energy energyAcc goalX goalY health homeX homeY hunger
hungerAcc jobs lastUpdate nextDecision routeCount routeCursor routeNodes social socialAcc state
wallet workSeconds x y""".split()
FIFO_WAIT = b"wait\t3\t28800\t28802\nwait\t1\t28800\t28800\n"
RESIDENTS = b"resident\t0\t831\t851\nresident\t1\t829\t851\nresident\t2\t829\t851\nresident\t3\t829\t851\n"


def canonical_json(value):
    return json.dumps(value, separators=(",", ":"), ensure_ascii=True).encode("ascii")


def synthetic_base():
    arrays = {name: [0] * (48 if name == "routeNodes" else 4) for name in COLUMNS}
    arrays.update(x=[831, 829, 829, 829], y=[851] * 4)
    state = {
        "v": 3, "capacity": 4, "time": 28802, "tickCount": 1,
        "playerX": 0, "playerY": 0, "treasury": 0, "food": 0, "medicine": 0,
        "production": 0, "treated": 0, "farmYield": 1, "arrays": arrays,
        "capacityOverrides": [["market", 1]],
        "admissionWaiting": [["market", [[3, 28800, 28802], [1, 28800]]]],
    }
    return canonical_json(state)


def verify(native_bin, native_sha256, target, root):
    tools = runpy.run_path(str(HERE / "package-native-neutral-admission-migration.py"))
    comparison = runpy.run_path(str(HERE / "verify-native-legacy-service-migration-bundle.py"))
    package, require, digest, read_regular = (tools[key] for key in ("package", "require", "digest", "read_regular"))
    first_dir, second_dir = root / "first", root / "second"
    first = package(native_bin, native_sha256, target, first_dir)
    second = package(native_bin, native_sha256, target, second_dir)
    require(first == second, "archive reports differ across builds")
    name = first["archive"]
    sidecar = name + ".sha256"
    maximum = tools["MAX_ARCHIVE_BYTES"]
    raw = read_regular(first_dir / name, maximum)
    manifest = f"{digest(raw)}  {name}\n".encode("ascii")
    require(digest(raw) == first["sha256"]
            and raw == read_regular(second_dir / name, maximum)
            and read_regular(first_dir / sidecar, 192) == read_regular(second_dir / sidecar, 192) == manifest,
            "migration archives or sidecars are not byte-reproducible")
    try:
        package(native_bin, native_sha256, target, first_dir)
    except FileExistsError:
        pass
    else:
        raise ValueError("packager allowed clobbering")
    require(read_regular(first_dir / name, maximum) == raw and read_regular(first_dir / sidecar, 192) == manifest,
            "refused archive replacement still modified output")

    contents = comparison["validate_archive"](raw, tools)
    extracted = root / "extracted"
    for relative, payload in contents.items():
        path = extracted / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open("xb") as file:
            file.write(payload)
        path.chmod(tools["LAYOUT"][relative][0])
    binary = extracted / tools["BINARY"]
    tools["check_native"](contents[tools["BINARY"]], target)
    require(digest(read_regular(binary, tools["LAYOUT"][tools["BINARY"]][1])) == native_sha256,
            "extracted binary does not match trusted pin")

    work = root / "isolated"
    work.mkdir()

    def process(argv, success=True, *, tool_path=""):
        result = subprocess.run(argv, cwd=work, env={"PATH": tool_path, "PYTHONDONTWRITEBYTECODE": "1"},
                                capture_output=True, check=False, timeout=30)
        if success:
            require(result.returncode == 0 and not result.stderr, "extracted neutral admission command failed")
        else:
            require(result.returncode != 0 and not result.stdout, "invalid extracted request was not refused")
        return result.stdout

    base = work / "frozen.json"
    frozen = synthetic_base()
    base.write_bytes(frozen)
    initial_mtime = base.stat().st_mtime_ns
    source_pin = digest(frozen)
    scripts = extracted / "scripts"
    geometry = ["--known-layout", "v0.4.126-base", "--place", "market"]
    exporter = [sys.executable, scripts / "export-legacy-neutral-admission.py", base, *geometry,
                "--require-base-sha256"]
    expected_projection = (
        b"SM-NEUTRAL-ADMISSION-V1\nvenue\t830\t850\t190\t120\t5700\t1\t28802\n"
        + RESIDENTS + FIFO_WAIT
    )
    require(process([*exporter, source_pin]) == expected_projection, "extracted exporter lost FIFO or geometry")
    process([*exporter, "0" * 64], success=False)

    checkpoint = work / "fresh.bin"
    handoff = [sys.executable, scripts / "migrate-pinned-legacy-neutral-admission.py", base, checkpoint,
               *geometry, "--source-sha256", source_pin, "--native-bin", binary, "--native-sha256"]
    process([*handoff, "0" * 64], success=False)
    require(not checkpoint.exists(), "a wrong native pin published a checkpoint")
    expected = b"scope\tneutral-admission-venue\ntime\t28802\nload\t1\t1\t0\t2\n" + RESIDENTS + FIFO_WAIT
    require(process([*handoff, native_sha256]) == expected,
            "migration returned the wrong scoped readback")
    checkpoint_bytes = checkpoint.read_bytes()
    require(process([binary, "status", checkpoint]) == expected,
            "actual extracted executable did not reopen the committed checkpoint")
    process([*handoff, native_sha256], success=False)
    require(checkpoint.read_bytes() == checkpoint_bytes, "migration clobbered an existing checkpoint")
    require((base.read_bytes(), base.stat().st_mtime_ns) == (frozen, initial_mtime),
            "migration modified its source")
    node = shutil.which("node")
    require(node is not None, "Node is required for the frozen journal comparison")
    tool_dir = root / "node-only-path"
    tool_dir.mkdir()
    (tool_dir / "node").symlink_to(Path(node).resolve())
    node_path = str(tool_dir)
    pair = work / "captured.json"
    journal = work / "captured.json.journal"
    old = json.loads(frozen)
    del old["admissionWaiting"]
    pair.write_bytes(canonical_json(old))
    delta = {"fields": {"admissionWaiting": json.loads(frozen)["admissionWaiting"]}, "arrays": {}}
    previous = digest(pair.read_bytes())
    record = {"seq": 1, "prev": previous, "delta": delta,
              "hash": digest(canonical_json([1, previous, delta]))}
    journal.write_bytes(canonical_json(record) + b"\n")
    evidence = json.loads(process([sys.executable, scripts / "audit-legacy-capture.py", pair,
                                  "--legacy-journal", journal, "--expect-materialized", base,
                                  "--emit-audit-pins"], tool_path=node_path))
    require(evidence["expected_bytes_matched"], "the extracted audit did not verify the exact fixture")
    pins = work / "trusted-fixture-pins.json"
    pins.write_bytes(canonical_json(evidence["pins"]))
    paired_options = ["--legacy-journal", journal]
    require(process([sys.executable, scripts / "export-legacy-neutral-admission.py", pair, *geometry,
                     "--require-capture-pins", pins, *paired_options], tool_path=node_path) == expected_projection,
            "extracted paired projection differs from the frozen bare counterpart")
    paired_native = work / "paired.bin"
    paired_handoff = [sys.executable, scripts / "migrate-pinned-legacy-neutral-admission.py", pair,
                      paired_native, *geometry, "--capture-pins", pins, *paired_options,
                      "--native-bin", binary, "--native-sha256", native_sha256]
    require(process(paired_handoff, tool_path=node_path) == expected and paired_native.read_bytes() == checkpoint_bytes,
            "extracted paired migration differed from the bare native checkpoint")
    paired_native.unlink()
    process(paired_handoff, success=False)
    require(not paired_native.exists(), "pair migration ran without the selected decoder runtime")
    journal.write_bytes(b" " + journal.read_bytes())
    process(paired_handoff, success=False, tool_path=node_path)
    require(not paired_native.exists(), "stale capture pins produced a native file")
    return first | {"schema": "simumonde-native-neutral-admission-migration-proof-v1",
                    "rebuild_byte_exact": True, "verified_bare_migrated": True,
                    "verified_pair_migrated": True, "pair_node_only_path": True,
                    "path_empty": True, "no_clobber": True, "waiting_rows": 2}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    tools = runpy.run_path(str(HERE / "package-native-legacy-service-migration.py"))
    tools["add_arguments"](parser)
    args = parser.parse_args()
    try:
        with tempfile.TemporaryDirectory(prefix="simumonde-neutral-admission-kit-") as directory:
            result = verify(args.native_bin, args.native_sha256, args.target, Path(directory))
    except (OSError, ValueError, tarfile.TarError, subprocess.SubprocessError):
        parser.exit(2, "neutral admission migration bundle verification failed\n")
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
