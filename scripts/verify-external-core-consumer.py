#!/usr/bin/env python3
"""Build and run an external neutral consumer, without the parent workspace."""

import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import tarfile
import tempfile
import tomllib

SCRIPTS = Path(__file__).resolve().parent
REPO = SCRIPTS.parent
FIXTURE = REPO / "fixtures" / "external-core-consumer"
DEMO = "external-signal-demo"
CORE = "simumonde-core"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def verify_graph(metadata, demo, embedded_core):
    """Match the exact reachable package graph, not the workspace's package names."""
    resolved = metadata["resolve"]
    packages = {package["id"]: package for package in metadata["packages"]}
    nodes = {node["id"]: node for node in resolved["nodes"]}
    by_name = {package["name"]: package for package in packages.values()}
    require(len(metadata["packages"]) == len(resolved["nodes"]) == len(packages) == len(nodes) == 2
            and set(by_name) == {DEMO, CORE} and set(packages) == set(nodes),
            "external fixture resolved packages outside the two-node graph")
    original, core = by_name[DEMO], by_name[CORE]
    demo_id, core_id = original["id"], core["id"]
    require(resolved["root"] == demo_id and metadata["workspace_members"] == [demo_id]
            and Path(metadata["workspace_root"]).resolve() == demo.resolve(),
            "external fixture did not resolve as its own workspace root")
    require(original["source"] is None and core["source"] is None
            and Path(original["manifest_path"]).resolve() == (demo / "Cargo.toml").resolve()
            and Path(core["manifest_path"]).resolve() == (embedded_core / "Cargo.toml").resolve(),
            "external fixture does not use just the staged local SDK")
    require(nodes[demo_id]["features"] == nodes[core_id]["features"] == []
            and nodes[core_id]["deps"] == [] and nodes[core_id]["dependencies"] == []
            and nodes[demo_id]["dependencies"] == [core_id],
            "core has features or outgoing dependencies, or is not the sole consumer dependency")
    require(nodes[demo_id]["deps"] == [{
        "name": "simumonde_core", "pkg": core_id,
        "dep_kinds": [{"kind": None, "target": None}],
    }], "external consumer requires one direct, unconditional normal edge to core")
    return demo_id, core_id


def compiled_graph(output, demo_id, core_id, executable):
    names = {("lib", "simumonde_core"): core_id, ("bin", DEMO): demo_id}
    seen = set()
    for line in output.splitlines():
        item = json.loads(line)
        if item.get("reason") != "compiler-artifact":
            continue
        target = item["target"]
        key = (tuple(target["kind"]), target["name"])
        require(len(key[0]) == 1, "unexpected artifact kind in external build")
        key = (key[0][0], key[1])
        require(key in names and key not in seen and item["package_id"] == names[key]
                and item["features"] == [] and item["profile"]["test"] is False
                and item["fresh"] is False, "unexpected artifact in the clean external build")
        seen.add(key)
        if key == ("bin", DEMO):
            require(Path(item["executable"]).resolve() == executable.resolve(),
                    "Cargo reported a different external executable")
    require(seen == set(names) and executable.is_file() and not executable.is_symlink(),
            "external build did not compile precisely the staged core library and its external consumer")


def stage_source_tree(work):
    embedded = work / "sdk" / "core"
    embedded.mkdir(parents=True)
    source = REPO / "crates" / CORE
    shutil.copyfile(source / "Cargo.toml", embedded / "Cargo.toml")
    shutil.copytree(source / "src", embedded / "src")
    project = tomllib.loads((REPO / "Cargo.toml").read_text(encoding="utf-8"))
    inherited = project["workspace"]["package"]
    lines = "\n".join(f"{key} = {json.dumps(inherited[key])}"
                      for key in ("version", "edition", "rust-version"))
    (embedded.parent / "Cargo.toml").write_text(
        f'[workspace]\nmembers = ["core"]\nresolver = "3"\n\n[workspace.package]\n{lines}\n',
        encoding="utf-8",
    )
    demo = work / "external"
    shutil.copytree(FIXTURE, demo)
    return demo, embedded


def verified_sdk_files(raw, verified, portable_source):
    """Reuse the SDK's verified byte identity, never extract tar paths."""
    require(hashlib.sha256(raw).hexdigest() == verified["sha256"]
            and len(raw) == verified["bytes"], "verified SDK bytes changed before consumer staging")
    required = {"Cargo.toml", "Cargo.lock", "SDK-SOURCE.json", "SHA256SUMS"}
    expected = set(verified["members"])
    require(required | {"src/lib.rs"} <= expected, "SDK report lacks library sources or metadata")
    files = {}
    with tarfile.open(fileobj=io.BytesIO(raw), mode="r:") as archive:
        for member in archive:
            name = member.name
            require(name in expected and name not in files and member.isfile()
                    and (name in required or portable_source.fullmatch(name)),
                    "noncanonical SDK member in consumer staging")
            source = archive.extractfile(member)
            require(source is not None, "verified SDK member is not readable")
            with source:
                files[name] = source.read(member.size + 1)
            require(len(files[name]) == member.size, "SDK extraction was truncated")
    require(files.keys() == expected, "consumer extraction differs from the verified SDK inventory")
    return files


def stage_packaged(work, packager, revision):
    published = packager["export"](revision, work / "published-sdk")
    archive = Path(published["archive"])
    verified = packager["verify"](revision, archive)
    require(verified["verified"] is True and published["revision"] == verified["revision"] == revision
            and published["sha256"] == verified["sha256"], "SDK publication and verification differ")
    raw = packager["regular"](archive, packager["LIMIT"])
    files = verified_sdk_files(raw, verified, packager["PORTABLE_SOURCE"])
    core = work / "sdk" / "core"
    core.parent.mkdir()
    packager["write_staged"](core, files)
    demo = work / "external"
    shutil.copytree(FIXTURE, demo)
    return demo, core, {"revision": revision, "archive_sha256": verified["sha256"]}


def prove_runtime(cli, directory):
    direct = directory / "continuous fixture"
    split = directory / "split fixture"
    env = {key: value for key, value in os.environ.items()
           if not key.upper().startswith(("CARGO", "RUST"))}

    def call(command, file, *extra, discard_reply=False):
        return subprocess.run(
            [cli, command, file, *extra], cwd=directory, env=env,
            stdout=subprocess.DEVNULL if discard_reply else subprocess.PIPE,
            stderr=subprocess.PIPE, timeout=8, check=False,
        )

    def state(command, file, *extra):
        result = call(command, file, *extra)
        require(result.returncode == 0, f"external program could not {command}")
        return json.loads(result.stdout)

    def reject(command, file, reason, *extra):
        before = file.read_bytes()
        result = call(command, file, *extra)
        require(result.returncode != 0 and not result.stdout and reason in result.stderr
                and file.read_bytes() == before, "external refusal wrote state or reported the wrong error")

    initial = {"sample": 5, "sum": 10, "observations": 0}
    require(state("init", direct) == state("init", split) == initial, "external seed differs")
    require(direct.read_bytes() == split.read_bytes(), "external seed is not deterministic")
    reject("init", split, b"AlreadyExists")
    require(state("step", split) == {"sample": 2, "sum": 15, "observations": 1},
            "first phase did not use the committed pre-phase snapshot")
    checkpoint = split.read_bytes()
    require(state("status", split) == {"sample": 2, "sum": 15, "observations": 1}
            and split.read_bytes() == checkpoint, "read-only reopen differs")
    reject("wrong-schema", split, b"SchemaMismatch")
    reject("reject", split, b"InvalidPayload")
    final = {"sample": 7, "sum": 17, "observations": 2}
    require(state("step", split) == state("two", direct) == final
            and split.read_bytes() == direct.read_bytes(),
            "independent second process does not match the uninterrupted two-phase checkpoint")
    checkpoint = split.read_bytes()
    require(state("status", split) == final and split.read_bytes() == checkpoint,
            "final reopen is not exact or read-only")
    plain_sha256 = hashlib.sha256(checkpoint).hexdigest()

    direct = directory / "continuous receipted fixture"
    split = directory / "split receipted fixture"
    require(state("receipt-init", direct) == state("receipt-init", split) == initial | {"revision": 0}
            and split.read_bytes() == direct.read_bytes(), "receipted seeds differ")
    reject("receipt-init", split, b"AlreadyExists")
    lost = call("receipt-first", split, discard_reply=True)
    require(lost.returncode == 0 and not lost.stderr, "first receipted commit failed")
    checkpoint = split.read_bytes()
    first_state = {"sample": 2, "sum": 15, "observations": 1, "revision": 1}
    require(state("receipt-status", split) == first_state and split.read_bytes() == checkpoint,
            "unacknowledged phase did not atomically publish both sections once")

    continuous = call("receipt-two", direct)
    applied = [{"revision": revision, "changed": True, "replayed": False}
               for revision in (1, 2)]
    require(continuous.returncode == 0
            and [json.loads(row) for row in continuous.stdout.splitlines()] == applied,
            "uninterrupted phase did not emit the original typed receipts")
    first_reply = applied[0] | {"replayed": True}
    require(state("receipt-first", split) == first_reply and split.read_bytes() == checkpoint,
            "lost reply replay changed the checkpoint or returned a different receipt")
    reject("receipt-conflict", split, b"ConflictingPayload")
    reject("receipt-stale", split, b"StaleRevision")
    require(state("receipt-second", split) == applied[1] and split.read_bytes() == direct.read_bytes(),
            "a fresh second phase does not match the uninterrupted receipted checkpoint")
    checkpoint = split.read_bytes()
    require(state("receipt-first", split) == first_reply
            and state("receipt-status", split) == final | {"revision": 2}
            and split.read_bytes() == checkpoint,
            "old receipt replay returned the latest revision or changed one of the sections")
    require(state("receipt-second", split) == applied[1] | {"replayed": True}
            and split.read_bytes() == checkpoint,
            "second receipt replay changed durable continuation")

    receipted = {"original_receipt": applied[0], "replayed_receipt": first_reply,
                 "final_revision": 2, "checkpoint_sha256": hashlib.sha256(checkpoint).hexdigest()}
    reject("clock-status", split, b"Malformed")
    direct = directory / "continuous clocked fixture"
    split = directory / "split clocked fixture"
    clock_start = initial | {"revision": 0, "ticks": 0, "batch": 0, "debt_ms": 0}
    require(state("clock-init", direct) == state("clock-init", split) == clock_start
            and split.read_bytes() == direct.read_bytes(), "clocked seeds differ")
    reject("receipt-status", split, b"Malformed")
    require(state("clock-first-receipt", split) == {"outcome": "unknown-or-evicted"},
            "unapplied composed receipt was reported as retained")
    schedule = [
        ("clock-advance", 1, 2, 2, 450, -2, 15),
        ("clock-pause", 2, 2, 0, 450, -2, 15),
        ("clock-resume", 3, 4, 2, 250, 0, 19),
    ]
    outputs = []
    for command, revision, ticks, batch, debt, sample, total in schedule:
        receipt = {"revision": revision, "ticks": ticks, "batch": batch, "replayed": False}
        require(state(command, split) == receipt, f"wrong receipt for {command}")
        outputs.append(receipt)
        checkpoint = split.read_bytes()
        clock_state = {"revision": revision, "ticks": ticks, "batch": batch, "debt_ms": debt,
                       "sample": sample, "sum": total, "observations": ticks}
        require(state("clock-status", split) == clock_state and split.read_bytes() == checkpoint,
                f"clock/components changed or disagreed after restarting {command}")
    complete = call("clock-all", direct)
    require(complete.returncode == 0
            and [json.loads(row) for row in complete.stdout.splitlines()] == outputs
            and direct.read_bytes() == checkpoint,
            "restarted clocked execution differs from the uninterrupted schedule")
    require(state("clock-pause", split) == outputs[1] | {"replayed": True}
            and split.read_bytes() == checkpoint, "old pause replay rewound the clock or its sections")
    require(state("clock-first-receipt", split)
            == {"outcome": "matched", "revision": 1, "ticks": 2, "batch": 2}
            and split.read_bytes() == checkpoint,
            "typed query returned a later composed frontier or rewrote the publication")
    clocked = clock_state | {"checkpoint_sha256": hashlib.sha256(checkpoint).hexdigest()}
    source = directory / "clock migration original"
    migrated = directory / "clock migration destination"
    require(state("clock-init", source) == clock_start
            and state("clock-advance", source) == outputs[0]
            and state("clock-pause", source) == outputs[1], "migration source did not build debt")
    source_bytes = source.read_bytes()
    source_state = state("clock-status", source)
    require(source_state == {"revision": 2, "ticks": 2, "batch": 0, "debt_ms": 450,
                             "sample": -2, "sum": 15, "observations": 2},
            "migration source is not the expected paused clock and components")
    backup = directory / "clock migration backup"
    require(state("clock-backup", source, backup) == {"backed_up": True}
            and backup.read_bytes() == source_bytes,
            "verified clocked backup did not copy the exact published profile")
    require(state("clock-status", backup) == source_state
            and state("clock-pause", backup) == outputs[1] | {"replayed": True}
            and backup.read_bytes() == source_bytes,
            "backup did not reopen with the paused clock, sections, and old receipt")
    require(state("clock-first-receipt", backup)
            == {"outcome": "matched", "revision": 1, "ticks": 2, "batch": 2}
            and backup.read_bytes() == source_bytes,
            "read-only receipt check did not survive an independent composed backup")
    reject("clock-backup", source, b"AlreadyExists", backup)
    require(source.read_bytes() == backup.read_bytes() == source_bytes,
            "backing up again changed source or existing destination")
    stage = directory / ".simumonde-stage-73-0"
    stage.write_bytes(source_bytes)
    missing = directory / "missing clock migration source"
    valid = {"committed": "valid-clocked-profile", "staging": "valid-clocked-profile",
             "authority": "committed-path-only"}
    require(state("clock-recovery", source, stage) == valid
            and state("clock-recovery", missing, stage) == valid | {"committed": "missing"}
            and not missing.exists() and source.read_bytes() == stage.read_bytes() == source_bytes,
            "typed recovery did not observe the explicit stage without promoting it")

    preview = state("clock-preview-upgrade", source)
    require(preview == {
        "published": False, "phase": 3, "next_revision": 0, "ticks": 2, "debt_ms": 450,
        "sections": [
            {"namespace": "external.accumulator", "target_version": 1, "disposition": "kept"},
            {"namespace": "external.signal", "target_version": 2, "disposition": "converted"},
        ],
    } and not migrated.exists() and source.read_bytes() == source_bytes,
            "migration preview did not match the approved plan or touched published data")
    origin = state("clock-upgrade", source, migrated)
    require(origin["revision"] == preview["next_revision"]
            and origin["ticks"] == preview["ticks"] and origin["debt_ms"] == preview["debt_ms"],
            "actual migration did not reproduce the previewed clock frontier")
    require(origin == source_state | {"revision": 0}
            and state("clock-wide-status", migrated) == origin and source.read_bytes() == source_bytes,
            "approved schema migration did not preserve the authoritative clock or original")
    originated = migrated.read_bytes()
    stage.write_bytes(migrated.read_bytes())
    require(state("clock-recovery", source, stage)
            == valid | {"staging": "incompatible-clocked-profile"}
            and source.read_bytes() == source_bytes and stage.read_bytes() == migrated.read_bytes(),
            "clocked recovery accepted a stage from a different declared profile")
    reject("clock-upgrade", source, b"AlreadyExists", migrated)
    require(migrated.read_bytes() == originated, "repeated migration replaced its destination")
    reject("clock-status", migrated, b"WrongPhase")
    reject("clock-wide-old-command", migrated, b"WrongPhase")
    resumed = {"revision": 1, "ticks": 4, "batch": 2, "replayed": False}
    require(state("clock-wide-resume", migrated) == resumed,
            "new generation did not apply the reused old key at revision zero")
    resumed_bytes = migrated.read_bytes()
    end = clock_state | {"revision": 1}
    require(state("clock-wide-status", migrated) == end
            and state("clock-wide-resume", migrated) == resumed | {"replayed": True}
            and migrated.read_bytes() == resumed_bytes
            and state("clock-status", source) == source_state and source.read_bytes() == source_bytes,
            "new receipt generation did not replay exactly or changed the old owner")
    migration = {
        "origin": origin, "resumed": end, "source_sha256": hashlib.sha256(source_bytes).hexdigest(),
        "migrated_sha256": hashlib.sha256(originated).hexdigest(),
        "resumed_sha256": hashlib.sha256(resumed_bytes).hexdigest(),
        "old_phase_refused": True, "old_key_applied_then_replayed": True,
    }
    return final, plain_sha256, receipted, clocked, migration


def build_and_run(stage, target, verifier):
    native_name = DEMO + (".exe" if target.endswith("-pc-windows-msvc") else "")
    with tempfile.TemporaryDirectory(prefix="simumonde-external-run-") as run:
        runner = Path(run).resolve()
        cli = runner / native_name
        with tempfile.TemporaryDirectory(prefix="simumonde-external-build-") as temp:
            work = Path(temp).resolve()
            demo, core, provenance = stage(work)
            lock = (demo / "Cargo.lock").read_bytes()
            sdk_lock = (core / "Cargo.lock").read_bytes() if provenance is not None else None
            target_dir = work / "fresh-target"
            target_dir.mkdir()
            env = os.environ | {"CARGO_TARGET_DIR": str(target_dir), "CARGO_NET_OFFLINE": "true"}

            def cargo(*args):
                return subprocess.check_output(
                    ["cargo", *args], cwd=demo, env=env, text=True, timeout=120
                )

            flags = ("--locked", "--offline", "--no-default-features")
            metadata = json.loads(cargo("metadata", *flags, "--format-version", "1",
                                        "--filter-platform", target))
            demo_id, core_id = verify_graph(metadata, demo, core)
            program = target_dir / target / "release" / native_name
            compiled_graph(cargo("build", *flags, "--target", target, "--release", "--bin", DEMO,
                                 "--message-format=json"), demo_id, core_id, program)
            require((demo / "Cargo.lock").read_bytes() == lock,
                    "offline locked external build changed its lockfile")
            require(sdk_lock is None or (core / "Cargo.lock").read_bytes() == sdk_lock,
                    "external compile changed the packaged SDK lockfile")
            verifier["executable_header"](program, target)
            shutil.copy2(program, cli)
        # Neither the source SDK, Cargo workspace nor build target exists during
        # any continuation; there is just the copied exe and the emitted files.
        require(not work.exists() and not demo.exists() and not core.exists(),
                "external continuation still has its source workspace")
        verifier["executable_header"](cli, target)
        final, checkpoint, receipted, clocked, migration = prove_runtime(cli, runner)
    return {"final": final, "checkpoint_sha256": checkpoint,
            "receipted": receipted, "clocked": clocked, "clocked_migration": migration}, provenance


def verify():
    exporter = runpy.run_path(str(SCRIPTS / "export-native-headless.py"))
    verifier = runpy.run_path(str(SCRIPTS / "verify-native-core-scenario-bundle.py"))
    packager = runpy.run_path(str(SCRIPTS / "package-native-core-sdk.py"))
    target, toolchain = exporter["rust_toolchain"]()
    verifier["native_target"](target)
    revision = packager["git"]("rev-parse", "--verify", "HEAD^{commit}").decode("ascii").strip()
    direct, _ = build_and_run(lambda work: (*stage_source_tree(work), None), target, verifier)
    packaged, provenance = build_and_run(
        lambda work: stage_packaged(work, packager, revision), target, verifier
    )
    require(direct == packaged, "packaged SDK changed external module behavior or checkpoint bytes")
    return {"target": target, "toolchain": toolchain, "graph": {DEMO: [CORE], CORE: []},
            "core_features": [], "runtime_workspace_removed": True, **direct,
            "packaged_sdk": provenance | {"matches_source_tree": True}}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.parse_args()
    try:
        print(json.dumps(verify(), sort_keys=True))
    except (OSError, ValueError, KeyError, subprocess.SubprocessError, tarfile.TarError) as error:
        parser.exit(1, f"external core consumer verification failed: {error}\n")


if __name__ == "__main__":
    main()
