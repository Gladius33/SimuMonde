#!/usr/bin/env python3
"""Check an extracted native navigation kit without the source tree on PATH."""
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


def wire(value):
    return json.dumps(value, separators=(",", ":"), ensure_ascii=True).encode("ascii")


def synthetic(reader):
    names = reader["CLASSIC_COLUMNS"] | reader["SOCIAL_COLUMNS"] | reader["ROUTE_COLUMNS"]
    columns = {key: [0] * (36 if key == "routeNodes" else 3) for key in sorted(names)}
    columns.update(x=[832, 827, 825], y=[853, 853, 852], goalX=[832, 832, 832], goalY=[853, 853, 852],
                   agentIds=[1, 2, 3], state=[0, 1, 1], lastUpdate=[28800, 28800, 28800])
    core = dict.fromkeys(("treasury", "food", "medicine", "production", "treated"), 0) | {"farmYield": 1}
    return (core | {"v": 3, "capacity": 3, "time": 28801, "tickCount": 3,
                    "seed": 73, "playerX": 831, "playerY": 851, "weather": "clair",
                    "speed": 2, "paused": False, "arrays": columns,
                    "capacityOverrides": [["market", 1]], "closedRoads": [], "admissionWaiting": []})


def verify(native_bin, native_sha256, target, root):
    tools = runpy.run_path(str(HERE / "package-native-historical-navigation.py"))
    compare = runpy.run_path(str(HERE / "verify-native-legacy-service-migration-bundle.py"))
    reader = runpy.run_path(str(HERE / "legacy-source-reader.py"))
    package, require, digest, read_regular = (tools[key] for key in ("package", "require", "digest", "read_regular"))
    one, two = root / "one", root / "two"
    first = package(native_bin, native_sha256, target, one)
    second = package(native_bin, native_sha256, target, two)
    name = first["archive"]
    sidecar = name + ".sha256"
    maximum = tools["SHARED"]["MAX_ARCHIVE_BYTES"]
    raw = read_regular(one / name, maximum)
    manifest = f"{digest(raw)}  {name}\n".encode("ascii")
    require(first == second and digest(raw) == first["sha256"]
            and raw == read_regular(two / name, maximum)
            and read_regular(one / sidecar, 192) == read_regular(two / sidecar, 192) == manifest,
            "non-reproducible navigation kit")
    try:
        package(native_bin, native_sha256, target, one)
    except FileExistsError:
        pass
    else:
        raise ValueError("navigation kit overwrote an output")
    require(raw == read_regular(one / name, maximum) and read_regular(one / sidecar, 192) == manifest,
            "refused replacement changed the existing kit")
    contents = compare["validate_archive"](raw, tools)
    extracted = root / "extracted"
    installer = HERE / "install-native-historical-navigation.py"

    def install(archive, destination, pinned, success=True):
        result = subprocess.run(
            [sys.executable, installer, archive, destination, "--archive-sha256", pinned,
             "--target", target],
            cwd=root, env={"PATH": "", "PYTHONDONTWRITEBYTECODE": "1"}, capture_output=True,
            check=False, timeout=30,
        )
        if success:
            require(result.returncode == 0 and not result.stderr, "pinned installation failed")
            return json.loads(result.stdout)
        require(result.returncode != 0 and not result.stdout, "invalid installation succeeded")
        return None

    rejected = root / "rejected"
    install(one / name, rejected, "0" * 64, success=False)
    require(not rejected.exists(), "wrong archive pin left a destination")
    occupied = root / "occupied"
    occupied.symlink_to(rejected, target_is_directory=True)
    install(one / name, occupied, first["sha256"], success=False)
    require(occupied.is_symlink() and not rejected.exists(), "installer followed an occupied path")
    install(one / name, extracted, first["sha256"], success=True)
    require(set(p.relative_to(extracted).as_posix() for p in extracted.rglob("*") if p.is_file())
            == set(contents) | {"SHA256SUMS"}, "unexpected installed paths")
    snapshot_install = {relative: (extracted / relative).read_bytes() for relative in contents}
    require(snapshot_install == contents, "installed files differ from independently inspected bytes")
    install(one / name, extracted, first["sha256"], success=False)
    require(all((extracted / relative).read_bytes() == data for relative, data in contents.items()),
            "refused replacement changed the existing installation")

    tampered = root / "tampered"
    tampered.mkdir()
    noncanonical = raw + b"\0" * 512
    impostor = digest(noncanonical)
    (tampered / name).write_bytes(noncanonical)
    (tampered / sidecar).write_bytes(f"{impostor}  {name}\n".encode("ascii"))
    install(tampered / name, rejected, impostor, success=False)
    require(not rejected.exists() and not list(root.glob(".simumonde-navigation-install-*")),
            "refused noncanonical archive left an installation")
    binary = extracted / tools["BINARY"]
    require(digest(read_regular(binary, tools["LAYOUT"][tools["BINARY"]][1])) == native_sha256,
            "extracted executable did not match its pin")
    work = root / "incoming"
    work.mkdir()

    def process(args, success=True, *, tool_path="", data=None):
        result = subprocess.run(args, cwd=work, env={"PATH": tool_path, "PYTHONDONTWRITEBYTECODE": "1"},
                                input=data, capture_output=True, check=False, timeout=30)
        if success:
            require(result.returncode == 0 and not result.stderr, "extracted navigation command failed")
        else:
            require(result.returncode != 0 and not result.stdout, "invalid extracted navigation command succeeded")
        return result.stdout

    changed = {"closedRoads": [1], "admissionWaiting": [["market", [[2, 28800], [1, 28800.5, 28801]]]]}
    historical = synthetic(reader)
    bare, base = work / "bare.json", work / "base.json"
    initial, recovered = wire(historical), wire(historical | changed)
    bare.write_bytes(recovered)
    base.write_bytes(initial)
    previous = digest(initial)
    delta = {"fields": changed, "arrays": {}}
    entry = {"seq": 1, "prev": previous, "delta": delta,
             "hash": digest(wire([1, previous, delta]))}
    journal = work / "base.json.journal"
    journal.write_bytes(wire(entry) + b"\n")
    scripts = extracted / "scripts"
    native, paired, backup = [work / label for label in ("native.bin", "paired.bin", "backup.bin")]
    options = ["--native-bin", binary, "--native-sha256", native_sha256]
    def handoff(source, destination, *trust, layout="v0.4.126-base"):
        return [sys.executable, scripts / "migrate-pinned-legacy-navigation.py", source,
                "--publish", destination, "--known-layout", layout, *options, *trust]

    plan = process([sys.executable, scripts / "migrate-pinned-legacy-navigation.py", bare, "--preflight",
                    "--known-layout", "v0.4.126-base", *options, "--source-sha256", digest(recovered)])
    planned = json.loads(plan)
    require(planned["published"] is False and not native.exists() and planned["native_sha256"] == native_sha256,
            "extracted native preflight did not preserve the no-publication contract")
    changed_effect = work / "unsupported-domain-effect.json"
    changed_payload = wire(historical | changed | {"farmYield": 1.5})
    changed_effect.write_bytes(changed_payload)
    process(handoff(changed_effect, native, "--source-sha256", digest(changed_payload)), success=False)
    require(not native.exists() and changed_effect.read_bytes() == changed_payload,
            "extracted navigation kit transferred an unsupported domain effect")
    bare_unreviewed = handoff(bare, native, "--source-sha256", digest(recovered), "--expect-plan-sha256", "0" * 64)
    process(bare_unreviewed, success=False)
    require(not native.exists(), "publication ignored the required exact plan")
    bare_command = handoff(bare, native, "--source-sha256", digest(recovered), "--expect-plan-sha256", digest(plan))
    status = process(bare_command)
    require(b"cut\tbase\t3\t73\t28801\t3\t0\t2\tclair\t831\t851\n" in status
            and b"closed\t0\t1\nlimit\tmarket\t1\nwait\tmarket\t2\t28800\t28800\n" in status
            and b"wait\tmarket\t1\t28800.5\t28801\n" in status,
            "extracted source lost its clock, closure or admission order")
    require(status == process([binary, "status", native]), "independent reopen changed the state")
    initial_native = native.read_bytes()
    load = process([binary, "admission-report", "base", native, "1"])
    blocked = process([binary, "admission-preview", "base", native, "3", "833", "853"])
    exit_path = process([binary, "admission-preview", "base", native, "1", "829", "853"])
    require(b"place\tmarket\t1\t1\t0\t2\t1\t0.75\t1\n" in load
            and b"gate\tmarket\tat-capacity\n" in blocked
            and b"frontier\t3\tclear\n" in exit_path and native.read_bytes() == initial_native,
            "extracted admission observations did not match the same physical published state")
    process(bare_command, success=False)
    require(native.read_bytes() == initial_native, "refused handoff changed the publication")

    withdrawal = work / "withdrawal.bin"
    require(process(handoff(bare, withdrawal, "--source-sha256", digest(recovered))) == status
            and withdrawal.read_bytes() == initial_native,
            "installed kit did not start withdrawal from the same authoritative cut")
    key = "historical-cut-kit-withdraw-01"
    command = [binary, "admission-wait-withdraw", "base", withdrawal, key]
    check = [binary, "admission-wait-withdraw-check", "base", withdrawal, key]
    exact = ["market", "3", "28800", "3"]
    process([*command, "market", "3", "28800.5", "3"], success=False)
    require(withdrawal.read_bytes() == initial_native, "refused withdrawal modified the installed cut")
    # Deliberately lose the first acknowledgement. A second process can
    # observe the committed state without using the original stdout.
    with subprocess.Popen([*command, *exact], cwd=work, env={"PATH": ""},
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE) as lost:
        lost.stdout.close()
        lost.stderr.read()
        require(lost.wait(timeout=30) != 0, "closed acknowledgement pipe unexpectedly succeeded")
    require(process([binary, "status", withdrawal])
            == status.replace(b"wait\tmarket\t2\t28800\t28800\n", b""),
            "withdrawal did not preserve the other request and exact recorded simulation state")
    process([binary, "advance", withdrawal, "historical-cut-kit-next-01", "100"])
    later = withdrawal.read_bytes()
    receipt = json.loads(process([*check, *exact]))
    replay = json.loads(process([*command, *exact]))
    require(receipt["outcome"] == "matched" and receipt["recorded_tick"] == 3
            and receipt["current_tick"] == 4 and replay["outcome"] == "replayed"
            and withdrawal.read_bytes() == later,
            "lost withdrawal acknowledgement could not be reconciled after a new tick")

    node = shutil.which("node")
    require(node is not None, "Node is required for the frozen reference journal")
    tools_dir = root / "node-only-path"
    tools_dir.mkdir()
    (tools_dir / "node").symlink_to(Path(node).resolve())
    node_path = str(tools_dir)
    observed = json.loads(process([sys.executable, scripts / "audit-legacy-capture.py", base,
                                   "--legacy-journal", journal, "--expect-materialized", bare,
                                   "--emit-audit-pins"], tool_path=node_path))
    require(observed["expected_bytes_matched"], "frozen pair unexpectedly differs from reference")
    pins = work / "trusted-cut.json"
    pins.write_bytes(wire(observed["pins"]))
    pair_command = handoff(base, paired, "--legacy-journal", journal, "--capture-pins", pins,
                           "--expect-plan-sha256", digest(plan))
    require(process(pair_command, tool_path=node_path) == status and paired.read_bytes() == initial_native,
            "native frozen pair differs from the independent bare projection")
    # A complete, independently pinned compaction predecessor and a
    # published successor with its retained predecessor must produce the
    # same typed plan as the verified bare cut. No automatic repair.
    compact_base = work / "compact.json"
    compact_journal = work / "compact.json.journal"
    compact_intent = work / "compact.json.compact"
    compact_lock = work / "compact.json.lock"
    retained = work / "retained-old.json"
    compact_journal.write_bytes(journal.read_bytes())
    compact_intent.write_bytes(wire({"previous": previous, "next": digest(recovered),
                                     "journal": digest(compact_journal.read_bytes())}))
    compact_lock.write_bytes(b"synthetic-released-lease")
    retained.write_bytes(initial)
    for side in ("predecessor", "successor"):
        compact_base.write_bytes(initial if side == "predecessor" else recovered)
        legacy = ["--legacy-journal", compact_journal, "--legacy-compaction-intent", compact_intent]
        if side == "successor":
            legacy += ["--legacy-compaction-predecessor", retained]
        audit_compact = json.loads(process([sys.executable, scripts / "audit-legacy-capture.py", compact_base,
                                           "--expect-materialized", bare, "--emit-audit-pins", *legacy],
                                          tool_path=node_path))
        require(audit_compact["expected_bytes_matched"], "frozen compact input differs from verified cut")
        compact_pins = work / f"{side}-pins.json"
        compact_pins.write_bytes(wire(audit_compact["pins"]))
        compact_output = work / f"{side}.bin"
        protect = (compact_base, compact_journal, compact_intent, compact_lock, compact_pins, retained)
        observed_compact = [path.read_bytes() for path in protect]
        cut = handoff(compact_base, compact_output, "--capture-pins", compact_pins,
                      "--expect-plan-sha256", digest(plan), *legacy)
        require(process(cut, tool_path=node_path) == status and compact_output.read_bytes() == initial_native,
                "reviewed compaction input did not produce the same native cut")
        require(all(path.read_bytes() == data for path, data in zip(protect, observed_compact)),
                "verified handoff mutated a compaction source")
    absent = work / "unproven-compaction.bin"
    compact_journal.write_bytes(b"")
    process(handoff(compact_base, absent, "--capture-pins", compact_pins,
                    "--expect-plan-sha256", digest(plan), *legacy), success=False, tool_path=node_path)
    require(not absent.exists(), "incomplete compaction evidence published a checkpoint")

    snapshots = {path: path.read_bytes() for path in (base, journal, bare, pins)}

    for path in (native, paired):
        applied = process([binary, "advance", path, "historical-cut-kit-001", "100"])
        require(applied.startswith(b"receipt\tapplied\t4\t1\n"), "native advance did not commit exactly one step")
        advanced = path.read_bytes()
        replay = process([binary, "advance", path, "historical-cut-kit-001", "100"])
        require(replay.startswith(b"receipt\treplayed\t4\t1\n") and path.read_bytes() == advanced,
                "native replay changed published bytes")
    advanced = native.read_bytes()
    require(paired.read_bytes() == advanced, "continuation after the pair is not byte-exact")
    process([binary, "backup", native, backup])
    require(backup.read_bytes() == advanced, "verified backup changed bytes")
    process([binary, "advance", backup, "historical-cut-kit-002", "100"])
    require(backup.read_bytes() != advanced and native.read_bytes() == advanced,
            "published backup is not an independent navigation owner")
    require(all(path.read_bytes() == previous for path, previous in snapshots.items()), "a frozen source changed")
    journal.write_bytes(b" " + snapshots[journal])
    invalid = work / "refused.bin"
    process(handoff(base, invalid, "--legacy-journal", journal, "--capture-pins", pins),
            success=False, tool_path=node_path)
    require(not invalid.exists(), "stale frozen journal evidence published a checkpoint")
    east_source, east_native, refused_east = (work / name for name in ("east.json", "east.bin", "east-as-base.bin"))
    east = historical | {"extraMarketAccounts": [{"id": "market-east", "cash": 100}],
                         "capacityOverrides": [["market", 0], ["market-east", 1]],
                         "admissionWaiting": [["market-east", [[2, 28800]]]]}
    east_payload = wire(east)
    east_source.write_bytes(east_payload)
    east_pin = ("--source-sha256", digest(east_payload))
    process(handoff(east_source, refused_east, *east_pin), success=False)
    require(not refused_east.exists(), "east checkpoint published with a mismatched declared geometry")
    east_status = process(handoff(east_source, east_native, *east_pin, layout="v0.4.126-east"))
    require(b"scope\tlegacy-east-navigation-cut\n" in east_status
            and b"limit\tmarket\t0\nlimit\tmarket-east\t1\nwait\tmarket-east\t2\t28800\t28800\n" in east_status
            and east_status == process([binary, "status", east_native])
            and east_source.read_bytes() == east_payload,
            "extracted kit did not reopen the independently declared east geometry")
    east_original = east_native.read_bytes()
    paired_frontier = work / "east-frontier.bin"
    process([binary, "backup", east_native, paired_frontier])
    selection = b"1\tclinic\n2\tmarket-east\n"
    command = [binary, "frontier-pair-step", "east", paired_frontier, "kit-east-frontier-first", "3", "2"]
    first_frontier = json.loads(process(command, data=selection))
    require(first_frontier["outcome"] == "applied" and first_frontier["tick"] == 4
            and len(first_frontier["rows"]) == 2
            and [row["resident"] for row in first_frontier["rows"]] == [1, 2]
            and first_frontier["rows"][0]["place"] != first_frontier["rows"][1]["place"]
            and first_frontier["rows"][1]["capacity"] == 1,
            "installed paired step did not publish both ordered venues under one tick")
    process([binary, "admission-capacity", "east", paired_frontier,
             "kit-east-frontier-close", "market-east", "0"])
    current = paired_frontier.read_bytes()
    observed = json.loads(process([binary, "observe-frontier", "east", paired_frontier, "4"],
                                  data=selection))
    require(observed["rows"][1]["capacity"] == 0
            and json.loads(process(command, data=selection))
                == (first_frontier | {"outcome": "replayed"}),
            "installed paired receipt was recomputed from a later checkpoint")
    process(command, data=b"2\tmarket-east\n1\tclinic\n", success=False)
    require(paired_frontier.read_bytes() == current and east_native.read_bytes() == east_original
            and east_source.read_bytes() == east_payload,
            "installed paired receipt retry changed the test checkpoint or its input")
    stage = work / ".simumonde-stage-42-0"
    stage.write_bytes(east_native.read_bytes())
    recovery = json.loads(process([binary, "recovery-verify", "base", native, stage]))
    require(recovery["committed"] == "valid-navigation-v2"
            and recovery["staging"] == "incompatible-navigation-v2"
            and recovery["authority"] == "committed-path-only",
            "extracted kit did not separate typed recovery from authority")
    reconciliation = json.loads(process([binary, "receipt-check-list", "base", native],
                                        data=b"historical-cut-kit-001\t100\nhistorical-cut-kit-001\t50\n"))
    require(reconciliation["results"] == [
        {"index": 0, "outcome": "matched", "world_tick": 4, "ticks": 1},
        {"index": 1, "outcome": "conflict"},
    ] and native.read_bytes() == advanced and stage.read_bytes() == east_native.read_bytes(),
        "extracted kit changed files or could not reconcile receipts")
    travel_files = {path: path.read_bytes() for path in (native, backup)}
    travel = json.loads(process([binary, "observe-travel", "base"], data=b"native.bin\t-\nbackup.bin\t-\n"))
    require(travel == {"scope": "neutral-historical-travel-observation-v1", "frames": 2, "active": 0,
                       "unchangedWithoutUpdate": 0, "unchangedWithUpdate": 0, "longestObservedSeconds": 0,
                       "endedEpisodes": 0, "endedEpisodesAtLeast300Seconds": 0}
            and all(path.read_bytes() == raw for path, raw in travel_files.items()),
            "extracted navigation toolkit did not read an empty neutral travel selection exactly")
    frame = process([binary, "render-frame", "base", native, "all"])
    later = process([binary, "render-frame", "base", backup, "all"])
    verified_frame = json.loads(process([binary, "render-frame-verify", "base", native, "all"], data=frame))
    stream = process([binary, "render-trace", "base", "all"], data=b"native.bin\nbackup.bin\n")
    process([binary, "render-frame-verify", "base", backup, "all"], success=False, data=frame)
    process([binary, "render-trace", "base", "all"], success=False, data=b"backup.bin\nnative.bin\n")
    require(verified_frame["exact"] and verified_frame["tick"] == 4 and frame.startswith(b"SMRFRM01")
            and stream == frame + later
            and all(path.read_bytes() == raw for path, raw in travel_files.items()),
            "extracted renderer contract failed the authoritative restart checks")
    # Exercise the supported early-reader profile through the installed
    # script, not a source-tree importer or an archived executable.
    early = synthetic(reader) | {"v": 2, **changed}
    for key in ("routeCount", "routeCursor", "routeNodes", "workSeconds"):
        early["arrays"].pop(key, None)
    early_source = work / "early-v2.json"
    early_target = work / "early-v2.bin"
    early_payload = wire(early)
    early_source.write_bytes(early_payload)
    early_pin = ["--source-sha256", digest(early_payload)]
    importer = [sys.executable, scripts / "migrate-pinned-legacy-navigation.py", early_source,
                "--known-layout", "v0.4.126-base", "--early-v2-reader-road-admission-cut",
                *options, *early_pin]
    exact_plan = process([*importer, "--preflight-exact-source"])
    details = json.loads(exact_plan)
    require(not early_target.exists() and details["published"] is False
            and details["source"]["closed_roads_and_admission_from_v2_reader"] is True,
            "installed v2 preview lost its exact source or created output")
    # Neither a similarly named narrower profile nor approval from another
    # source is authority for this composed handoff.
    narrow = [arg if arg != "--early-v2-reader-road-admission-cut" else "--early-v2-reader-road-cut"
              for arg in importer]
    process([*narrow, "--preflight-exact-source"], success=False)
    process([*importer, "--publish", early_target], success=False)
    process([*importer, "--expect-source-plan-sha256", "0" * 64,
             "--publish", early_target], success=False)
    require(not early_target.exists() and early_source.read_bytes() == early_payload,
            "refused installed v2 review unexpectedly published or changed the source")
    review = ["--expect-source-plan-sha256", digest(exact_plan)]
    installed_cut = process([*importer, *review, "--publish", early_target])
    require(installed_cut == status and early_target.read_bytes() == initial_native,
            "extracted v2 and v3 profiles did not yield the same native cut")
    frozen = (early_target.read_bytes(), early_target.stat().st_mtime_ns)
    readback = json.loads(process([*importer, *review, "--verify-existing", early_target]))
    require(readback["exact"] is True
            and (early_target.read_bytes(), early_target.stat().st_mtime_ns) == frozen,
            "installed exact v2 verification rewrote or did not match the checkpoint")
    changed_early = work / "early-v2-other-source.json"
    changed_early_payload = early_payload + b"\n"
    changed_early.write_bytes(changed_early_payload)
    swapped = [str(changed_early) if arg == early_source else
               digest(changed_early_payload) if arg == digest(early_payload) else arg
               for arg in importer]
    different_plan = process([*swapped, "--preflight-exact-source"])
    require(different_plan != exact_plan, "review did not bind the exact early-source bytes")
    fresh_refused = work / "early-v2-mismatched-approval.bin"
    process([*swapped, *review, "--publish", fresh_refused], success=False)
    process([*swapped, *review, "--verify-existing", early_target], success=False)
    require(not fresh_refused.exists()
            and (early_target.read_bytes(), early_target.stat().st_mtime_ns) == frozen
            and changed_early.read_bytes() == changed_early_payload,
            "old approval altered an existing or fresh v2 checkpoint")
    process([binary, "advance", early_target, "historical-cut-kit-001", "100"])
    require(early_target.read_bytes() == advanced and early_source.read_bytes() == early_payload,
            "installed early cut restart diverged or modified the source")
    return first | {"schema": "simumonde-historical-navigation-kit-proof-v1",
                    "bare_path_empty": True, "pair_node_only_path": True, "binaries_match": True,
                    "exact_pair_continuation": True, "receipt_and_backup_verified": True,
                    "verified_east_geometry": True, "verified_read_only_recovery": True,
                    "verified_reviewed_publication": True, "verified_compaction_cuts": True,
                    "verified_neutral_travel_observation": True, "verified_admission_observations": True,
                    "verified_restored_render_contract": True,
                    "verified_pinned_read_only_install": True,
                    "verified_installed_wait_withdrawal": True,
                    "verified_installed_v2_road_admission": True,
                    "verified_installed_v2_exact_approval": True,
                    "verified_installed_atomic_dual_venue_frontier": True}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    helpers = runpy.run_path(str(HERE / "package-native-legacy-service-migration.py"))
    helpers["add_arguments"](parser)
    args = parser.parse_args()
    try:
        with tempfile.TemporaryDirectory(prefix="simumonde-navigation-kit-") as directory:
            result = verify(args.native_bin, args.native_sha256, args.target, Path(directory))
    except (OSError, ValueError, tarfile.TarError, subprocess.SubprocessError):
        parser.exit(2, "historical navigation kit verification failed\n")
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
