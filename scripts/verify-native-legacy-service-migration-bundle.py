#!/usr/bin/env python3
"""Exercise a deterministic Linux migration kit from an isolated extraction."""

import argparse
import io
import json
import os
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


def wire(value):
    return json.dumps(value, separators=(",", ":"), ensure_ascii=True).encode("ascii")


def validate_archive(raw, tools):
    require, layout = tools["require"], tools["LAYOUT"]
    files = {}
    manifest = None
    with tarfile.open(fileobj=io.BytesIO(raw), mode="r:") as archive:
        for index, member in enumerate(archive):
            name = member.name
            require(index <= len(layout) and name not in files and member.isfile(),
                    "duplicate or invalid kit member")
            require((name == "SHA256SUMS" and manifest is None) or name in layout,
                    "kit contains an unexpected path")
            mode, maximum = layout.get(name, (0o644, 4096))
            require(member.mode == mode and 0 < member.size <= maximum, "kit member outside bounds")
            with archive.extractfile(member) as source:
                data = source.read(maximum + 1)
            require(len(data) == member.size, "kit member length mismatch")
            if name == "SHA256SUMS":
                manifest = data
            else:
                files[name] = data
    require(manifest is not None and tools["canonical_archive"](files) == raw,
            "kit is missing files or is noncanonical; checksums did not verify")
    return files


def synthetic_capture(directory, digest):
    base = directory / "frozen.json"
    journal = base.with_suffix(".json.journal")
    expected = directory / "expected.json"
    state = {
        "v": 3, "capacity": 3, "time": 28800, "tickCount": 7,
        "playerX": 0, "playerY": 0, "treasury": 0, "food": 0, "medicine": 0,
        "production": 0, "treated": 0, "farmYield": 1,
        "arrays": {name: [0] * (36 if name == "routeNodes" else 3) for name in COLUMNS},
        "serviceWaiting": [[0, 28800]],
    }
    raw = wire(state)
    fields = {"time": 28805.25, "tickCount": 8, "serviceWaiting": [[4, 28800.25], [2, 28801]]}
    delta = {"fields": fields, "arrays": {}}
    previous = digest(raw)
    record = {"seq": 1, "prev": previous, "delta": delta,
              "hash": digest(wire([1, previous, delta]))}
    base.write_bytes(raw)
    journal.write_bytes(wire(record) + b"\n")
    expected.write_bytes(wire(state | fields))
    return base, journal, expected


def verify(native_bin, native_sha256, target, root):
    tools = runpy.run_path(str(HERE / "package-native-legacy-service-migration.py"))
    package, require, digest = (tools[key] for key in ("package", "require", "digest"))
    first_dir, second_dir = root / "first", root / "second"
    first = package(native_bin, native_sha256, target, first_dir)
    second = package(native_bin, native_sha256, target, second_dir)
    require(first == second, "archive reports differ across builds")
    name = first["archive"]
    sidecar = name + ".sha256"
    read_regular = tools["read_regular"]
    raw = read_regular(first_dir / name, tools["MAX_ARCHIVE_BYTES"])
    checksum = f"{digest(raw)}  {name}\n".encode("ascii")
    require(digest(raw) == first["sha256"]
            and raw == read_regular(second_dir / name, tools["MAX_ARCHIVE_BYTES"])
            and read_regular(first_dir / sidecar, 192) == read_regular(second_dir / sidecar, 192) == checksum,
            "migration archives or sidecars are not byte-reproducible")
    try:
        package(native_bin, native_sha256, target, first_dir)
    except FileExistsError:
        pass
    else:
        raise ValueError("packager allowed clobbering")
    require(read_regular(first_dir / name, tools["MAX_ARCHIVE_BYTES"]) == raw
            and read_regular(first_dir / sidecar, 192) == checksum,
            "refused archive replacement still modified output")

    contents = validate_archive(raw, tools)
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
    node = shutil.which("node")
    require(node is not None, "an installed Node.js is required; nothing is downloaded")
    env = {"PATH": str(Path(node).resolve().parent), "PYTHONDONTWRITEBYTECODE": "1"}

    def process(argv, success=True, *, native=False):
        result = subprocess.run(argv, cwd=work, env={"PATH": ""} if native else env,
                                capture_output=True, check=False, timeout=30)
        if success:
            require(result.returncode == 0 and not result.stderr, "extracted migration command failed")
        else:
            require(result.returncode != 0 and not result.stdout, "invalid extracted request was not refused")
        return result.stdout

    require(process([str(Path(node).resolve()), "--version"]).startswith(b"v24."),
            "qualification requires the installed Node.js 24 series")
    base, journal, expected = synthetic_capture(work, digest)
    scripts = extracted / "scripts"
    audit = process([sys.executable, scripts / "audit-legacy-capture.py", base,
                     "--legacy-journal", journal, "--expect-materialized", expected, "--emit-audit-pins"])
    report = json.loads(audit)
    wanted_pins = {"schema": "simumonde-legacy-journal-pins-v1", "evidence": "verified_frozen_pair",
                   "records": 1,
                   "sha256": {label: digest(path.read_bytes()) for label, path in
                              (("base", base), ("journal", journal), ("materialized", expected))}}
    require(report.get("status") == "verified" and report.get("expected_bytes_matched") is True
            and report.get("pins") == wanted_pins, "unexpected extracted capture proof")
    pins = work / "trusted.json"
    pins.write_bytes(wire(wanted_pins))
    projection = process([sys.executable, scripts / "export-legacy-game-queue.py", base,
                          "--legacy-journal", journal, "--require-capture-pins", pins, "--include-count"])
    require(projection == b"SM-LEGACY-GAME-QUEUE-V2\n3\t28805.25\t8\t2\n1\t28801\n2\t28800.25\n",
            "extracted exporter did not emit the exact counted queue")
    originals = {path: (path.read_bytes(), path.stat().st_mtime_ns) for path in (base, journal, expected, pins)}
    checkpoint = work / "fresh.bin"
    handoff = [sys.executable, scripts / "migrate-pinned-legacy-game-queue.py", base, checkpoint,
               "--legacy-journal", journal, "--capture-pins", pins, "--native-bin", binary, "--native-sha256"]
    process([*handoff, "0" * 64], success=False)
    require(not checkpoint.exists(), "a wrong native pin published a checkpoint")
    migrated = process([*handoff, native_sha256])
    expected_status = (
        b"scope\tlegacy-gameplay-service-queue\nfrontier\t28805.25\t8\t3\n"
        b"waiting\t1\t28801\nwaiting\t2\t28800.25\n"
    )
    require(migrated == expected_status, "migration returned the wrong scoped readback")
    checkpoint_bytes = checkpoint.read_bytes()
    require(process([binary, "status", checkpoint], native=True) == expected_status,
            "actual extracted executable did not reopen the committed checkpoint")
    process([*handoff, native_sha256], success=False)
    require(checkpoint.read_bytes() == checkpoint_bytes, "migration clobbered an existing checkpoint")
    require(originals == {path: (path.read_bytes(), path.stat().st_mtime_ns) for path in originals},
            "migration modified its source or trusted pins")
    return first | {"schema": "simumonde-native-legacy-service-migration-proof-v1",
                    "rebuild_byte_exact": True, "verified_pair_migrated": True,
                    "counted_projection": True, "no_clobber": True, "waiting_rows": 2}


def main():
    tools = runpy.run_path(str(HERE / "package-native-legacy-service-migration.py"))
    parser = argparse.ArgumentParser(description=__doc__)
    tools["add_arguments"](parser)
    args = parser.parse_args()
    try:
        with tempfile.TemporaryDirectory(prefix="simumonde-migration-kit-") as directory:
            result = verify(args.native_bin, args.native_sha256, args.target, Path(directory))
    except (OSError, ValueError, tarfile.TarError, subprocess.SubprocessError):
        parser.exit(2, "legacy service migration bundle verification failed\n")
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
