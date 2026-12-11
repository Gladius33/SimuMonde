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


def synthetic_base(admission_map=False):
    arrays = {name: [0] * (48 if name == "routeNodes" else 4) for name in COLUMNS}
    arrays.update(x=[831, 829, 829, 829], y=[851] * 4)
    state = {
        "v": 3, "capacity": 4, "time": 28802, "tickCount": 1,
        "playerX": 0, "playerY": 0, "treasury": 0, "food": 0, "medicine": 0,
        "production": 0, "treated": 0, "farmYield": 1, "arrays": arrays,
        "capacityOverrides": [["market", 1]],
        "admissionWaiting": [["market", [[3, 28800, 28802], [1, 28800]]]],
    }
    if admission_map:
        arrays.update(x=[831, 829, 1291, 1289], y=[851, 851, 771, 771])
        state["capacityOverrides"] = [["market", 1], ["clinic", 1]]
        state["admissionWaiting"] = [["market", [[1, 28800, 28802]]], ["clinic", [[3, 28801]]]]
    return canonical_json(state)


def verify(native_bin, native_sha256, target, root, admission_map=False):
    tools = runpy.run_path(str(HERE / "package-native-neutral-admission-migration.py"))
    comparison = runpy.run_path(str(HERE / "verify-native-legacy-service-migration-bundle.py"))
    package, require, digest, read_regular = (tools[key] for key in ("package", "require", "digest", "read_regular"))
    first_dir, second_dir = root / "first", root / "second"
    first = package(native_bin, native_sha256, target, first_dir, admission_map)
    second = package(native_bin, native_sha256, target, second_dir, admission_map)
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
        package(native_bin, native_sha256, target, first_dir, admission_map)
    except FileExistsError:
        pass
    else:
        raise ValueError("packager allowed clobbering")
    require(read_regular(first_dir / name, maximum) == raw and read_regular(first_dir / sidecar, 192) == manifest,
            "refused archive replacement still modified output")

    layout = tools["layout_for"](admission_map)
    logical_bin = tools["MAP_BINARY"] if admission_map else tools["BINARY"]
    contents = comparison["validate_archive"](raw, tools | {
        "LAYOUT": layout, "canonical_archive": lambda files: tools["canonical_archive"](files, admission_map),
    })
    extracted = root / "extracted"
    for relative, payload in contents.items():
        path = extracted / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open("xb") as file:
            file.write(payload)
        path.chmod(layout[relative][0])
    binary = extracted / logical_bin
    tools["check_native"](contents[logical_bin], target)
    require(digest(read_regular(binary, layout[logical_bin][1])) == native_sha256,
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

    recipient = [sys.executable, HERE / "install-native-neutral-admission-migration.py", first_dir / name,
                 "--archive-sha256", first["sha256"], "--native-sha256", native_sha256, "--target", target]
    if admission_map:
        recipient.append("--admission-map")
    inspection = json.loads(process(recipient))
    require(inspection["installed"] is False and inspection["executed"] is False, "inspection executed or wrote")
    recipient_dir = work / "recipient"
    installed = json.loads(process([*recipient, "--install", recipient_dir]))
    actual = recipient_dir / logical_bin
    require(installed["installed"] is True and installed["executed"] is False
            and actual.read_bytes() == contents[logical_bin], "recipient install does not match the reviewed kit")
    verified = json.loads(process([*recipient, "--verify-install", recipient_dir]))
    require(verified["existing_install_verified"] is True and verified["executed"] is False,
            "existing installation did not verify read-only")
    process([*recipient, "--install", recipient_dir], success=False)
    wrong = work / "untrusted-recipient"
    wrong_pin = recipient.copy()
    wrong_pin[wrong_pin.index("--archive-sha256") + 1] = "0" * 64
    process([*wrong_pin, "--install", wrong], success=False)
    require(not wrong.exists() and actual.read_bytes() == contents[logical_bin], "refused install modified output")
    retained = recipient_dir / "QUICKSTART.md"
    original_doc = retained.read_bytes()
    retained.write_bytes(original_doc + b"\n")
    process([*recipient, "--verify-install", recipient_dir], success=False)
    require(retained.read_bytes() == original_doc + b"\n", "readback modified the installation")
    retained.write_bytes(original_doc)
    binary, extracted = actual, recipient_dir

    base = work / "frozen.json"
    frozen = synthetic_base(admission_map)
    base.write_bytes(frozen)
    initial_mtime = base.stat().st_mtime_ns
    source_pin = digest(frozen)
    scripts = extracted / "scripts"
    geometry = ["--known-layout", "v0.4.126-base"]
    geometry += (["--map-place", "clinic", "--map-place", "market"] if admission_map
                 else ["--place", "market"])
    exporter = [sys.executable, scripts / "export-legacy-neutral-admission.py", base, *geometry,
                "--require-base-sha256"]
    expected_projection = (
        b"SM-NEUTRAL-ADMISSION-V1\nvenue\t830\t850\t190\t120\t5700\t1\t28802\n"
        + RESIDENTS + FIFO_WAIT
    )
    if admission_map:
        residents = (b"resident\t0\t831\t851\nresident\t1\t829\t851\n"
                     b"resident\t2\t1291\t771\nresident\t3\t1289\t771\n")
        waiting_a = b"wait\t0\t1\t28800\t28802\n"
        waiting_b = b"wait\t1\t3\t28801\t28801\n"
        expected_projection = (
            b"SM-NEUTRAL-ADMISSION-MAP-V1\ntime\t28802\n"
            b"place\t0\t830\t850\t190\t120\t5700\t1\n"
            b"place\t1\t1290\t770\t190\t130\t2470\t1\n"
            + residents + waiting_a + waiting_b
        )
    require(process([*exporter, source_pin]) == expected_projection, "extracted exporter lost FIFO or geometry")
    process([*exporter, "0" * 64], success=False)

    checkpoint = work / "fresh.bin"
    handoff = [sys.executable, scripts / "migrate-pinned-legacy-neutral-admission.py", base, checkpoint,
               *geometry, "--source-sha256", source_pin, "--native-bin", binary, "--native-sha256"]
    process([*handoff, "0" * 64], success=False)
    require(not checkpoint.exists(), "a wrong native pin published a checkpoint")
    expected = b"scope\tneutral-admission-venue\ntime\t28802\nload\t1\t1\t0\t2\n" + RESIDENTS + FIFO_WAIT
    if admission_map:
        expected = (b"scope\tneutral-admission-map\ntime\t28802\nload\t0\t1\t1\t0\t1\n"
                    + waiting_a + b"load\t1\t1\t1\t0\t1\n" + waiting_b + residents)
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
    if admission_map:
        direct = work / "direct-clocked.bin"
        direct_args = paired_handoff[:3] + [direct] + paired_handoff[4:] + ["--clock-ttl", "1"]
        plan = process(direct_args[:3] + direct_args[4:] + ["--clock-source-preflight"], tool_path=node_path)
        reviewed = direct_args + ["--expect-clock-source-plan-sha256", digest(plan)]
        direct_status = process(reviewed, tool_path=node_path)
        received = json.loads(process([*reviewed, "--verify-clock-seed"], tool_path=node_path))
        require(received["exact"] is True and received["written"] is False
                and received["checkpoint_sha256"] == digest(direct.read_bytes()),
                "the recipient did not verify the exact initial clocked map")
    paired_native.unlink()
    process(paired_handoff, success=False)
    require(not paired_native.exists(), "pair migration ran without the selected decoder runtime")
    journal.write_bytes(b" " + journal.read_bytes())
    process(paired_handoff, success=False, tool_path=node_path)
    require(not paired_native.exists(), "stale capture pins produced a native file")
    if admission_map:
        timed, copy, absent = [work / name for name in ("clocked.bin", "clocked-backup.bin", "missing.bin")]
        seeded = process([binary, "clock-seed", checkpoint, timed, "1"])
        require(waiting_a in seeded and waiting_b in seeded, "clock did not copy both admitted queues")
        require(seeded == direct_status and timed.read_bytes() == direct.read_bytes(),
                "direct clocked handoff differs from the same separately verified steps")
        required = work / "rejected-clocked.bin"
        process(direct_args[:3] + [required] + direct_args[4:], success=False, tool_path=node_path)
        require(not required.exists(), "stale capture evidence published a clocked state")

        first_tick = process([binary, "clock-advance", timed, "neutral-clock-001", "0", "1000", "running"])
        require(waiting_a in first_tick and waiting_b not in first_tick,
                "clock did not preserve the exact TTL frontier for one venue")
        process([binary, "clock-backup", timed, copy])
        require(timed.read_bytes() == copy.read_bytes(), "clocked map backup changed validated bytes")
        stage = work / ".simumonde-stage-135-1"
        stage.write_bytes(copy.read_bytes())
        recovery = process([binary, "clock-recovery-check", absent, stage])
        require(recovery.endswith(b"committed\tmissing\nstaging\tvalid-state\n") and not absent.exists(),
                "valid orphan became authoritative or was misclassified")
        before_preview = copy.read_bytes()
        forecast = process([binary, "clock-preview", copy, "neutral-clock-002", "1", "1000", "running"])
        require(forecast.startswith(b"preview\tfresh\t2\t2\t1\n")
                and copy.read_bytes() == before_preview, "extracted preview changed the publication")
        resumed = process([binary, "clock-advance", copy, "neutral-clock-002", "1", "1000", "running"])
        require(forecast.split(b"\n", 1)[1] == resumed.split(b"\n", 1)[1],
                "extracted prediction and actual publication disagree")
        require(b"wait\t" not in resumed and waiting_a in process([binary, "clock-status", timed]),
                "backed-up map did not restart independently at the correct expiry")
        require(checkpoint.read_bytes() == checkpoint_bytes, "clocked map modified the migration source")
        before_report = timed.read_bytes()
        waiting = process([binary, "clock-report", timed, "3"])
        require(waiting == (b"scope\tneutral-admission-waiting-report\n"
                            b"waiting\t0\t1\t3\t3\t1\t0\n"
                            b"waiting\t1\t0\t0\t0\t0\t0\n")
                and timed.read_bytes() == before_report,
                "extracted kit waiting report did not match the saved frontier")
        closed = process([binary, "set-limit", checkpoint, "0", "0"])
        require(waiting_a not in closed and waiting_b in closed
                and b"load\t0\t0\t1\t1\t0\n" in closed,
                "closing one native place unexpectedly changed another queue")
        frozen_bundle, successor, altered = [work / name for name in ("seed.bundle", "successor.bundle", "altered.bundle")]
        full_args = [sys.executable, scripts / "migrate-pinned-legacy-neutral-admission.py", base,
                     "--known-layout", "v0.4.126-base-full", "--clock-bundle", "--clock-ttl", "1",
                     "--source-sha256", source_pin, "--native-bin", binary, "--native-sha256", native_sha256]
        for place in ("market", "clinic", "farm", "homes", "depot"):
            full_args += ["--map-place", place]
        full_plan = process([*full_args, "--clock-source-preflight"])
        process([*full_args[:3], frozen_bundle, *full_args[3:],
                 "--expect-clock-source-plan-sha256", digest(full_plan)])
        frozen_pin = digest(frozen_bundle.read_bytes())
        key = "extracted-fork-001"
        fork_args = [sys.executable, scripts / "fork-pinned-neutral-admission-bundle.py", frozen_bundle,
                     "--source-sha256", frozen_pin, "--native-bin", binary, "--native-sha256", native_sha256,
                     "--key", key, "--revision", "0", "--elapsed-ms", "1000", "--mode", "running"]
        draft = process(fork_args)
        reviewed = [*fork_args, "--expect-review-sha256", digest(draft)]
        require(not successor.exists() and json.loads(draft)["preview"]["published"] is False,
                "bundle preview published a state")
        process([*fork_args, "--expect-review-sha256", "0" * 64, "--publish", successor], success=False)
        require(not successor.exists(), "wrong review pin published a bundle")
        result = json.loads(process([*reviewed, "--publish", successor]))
        readback = json.loads(process([*reviewed, "--verify-existing", successor]))
        require(result["published"] is True and readback["verified_existing"] is True
                and readback["published"] is False and result["successor_sha256"] == digest(successor.read_bytes()),
                "extracted bundle continuation did not verify")
        process([binary, "bundle-fork-advance", frozen_bundle, altered, "extracted-fork-alt", "0", "1000", "running"])
        require(process([binary, "bundle-catalogue-json", altered]) == process([binary, "bundle-catalogue-json", successor]),
                "alternate trial did not have the same visible frontier")
        process([*reviewed, "--verify-existing", altered], success=False)
        require(digest(frozen_bundle.read_bytes()) == frozen_pin, "recipient changed the pinned input bundle")
    schema = ("simumonde-native-neutral-admission-map-migration-proof-v1" if admission_map
              else "simumonde-native-neutral-admission-migration-proof-v1")
    return first | {"schema": schema,
                    "rebuild_byte_exact": True, "verified_bare_migrated": True,
                    "verified_pair_migrated": True, "pair_node_only_path": True,
                    "path_empty": True, "no_clobber": True, "recipient_install_exact": True, "source_bound_clock_seed_verified": admission_map, "waiting_rows": 2,
                    "places": 2 if admission_map else 1, "verified_clocked_map_restart": admission_map, "verified_waiting_report": admission_map, "verified_clock_preview": admission_map, "verified_direct_clock_migration": admission_map,
                    "verified_reviewed_bundle_successor": admission_map}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    tools = runpy.run_path(str(HERE / "package-native-legacy-service-migration.py"))
    tools["add_arguments"](parser)
    parser.add_argument("--admission-map", action="store_true")
    args = parser.parse_args()
    try:
        with tempfile.TemporaryDirectory(prefix="simumonde-neutral-admission-kit-") as directory:
            result = verify(args.native_bin, args.native_sha256, args.target, Path(directory), args.admission_map)
    except (OSError, ValueError, tarfile.TarError, subprocess.SubprocessError):
        parser.exit(2, "neutral admission migration bundle verification failed\n")
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
