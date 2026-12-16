#!/usr/bin/env python3
"""Verify exactly the core scenario bundle and use its extracted native executable."""
import argparse
from filecmp import cmp
import hashlib
import io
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
ARCHIVE_LIMIT = 128 * 1024 * 1024
AUX_LIMIT = 128 * 1024
MANIFEST_LIMIT = 1024
SHA256 = re.compile(r"[0-9a-f]{64}")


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
    require(path.is_file() and not path.is_symlink(), "scenario binary must be a regular file")
    with path.open("rb") as source:
        verify_executable_header(source, target)


def verify_executable_header(source, target):
    """Check the target from an already pinned byte stream without extracting."""
    system, arch = native_target(target)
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


def verify_detached_journal(root, run, refused, initial, published, final):
    """The recipient has only a separately retained origin and journal."""
    journal = root / "independent recipient.workload"
    input_bytes = b"core-bundle-first-01 125\ncore-bundle-second-01 75\n"
    journal.write_bytes(input_bytes)
    snapshots = {path: path.read_bytes() for path in (initial, published)}
    verdict = {"verified": True, "journal_intervals": 2, "state": final}
    require(run("verify-journal", initial, journal, published) == verdict,
            "packaged verifier did not reconstruct every receipt and byte of state")
    for bad, diagnostic in (
        (input_bytes.splitlines(keepends=True)[0], b"cover every"),
        (b"".join(reversed(input_bytes.splitlines(keepends=True))), b"ordered published receipts"),
    ):
        journal.write_bytes(bad)
        refused("verify-journal", initial, journal, published, diagnostic=diagnostic)
        require(journal.read_bytes() == bad, "invalid journal was modified")
    journal.write_bytes(input_bytes)
    require(run("verify-journal", initial, journal, published) == verdict
            and journal.read_bytes() == input_bytes
            and all(path.read_bytes() == before for path, before in snapshots.items()),
            "detached journal verification unexpectedly changed an input")
    return {"intervals": 2, "exact_state_and_receipts": True, "read_only": True}


def verify_detached_wakeup_equivalence(root, run, refused, origin, left):
    left_journal = root / "wakeup left.work"
    alt_journal = root / "wakeup right.work"
    alternate = root / "wakeup alternative.bin"
    left_journal.write_bytes(b"core-bundle-first-01 125\ncore-bundle-second-01 75\n")
    alternate_inputs = b"".join(f"wakeup-split-alt-{i:02} 50\n".encode() for i in range(4))
    alt_journal.write_bytes(alternate_inputs)
    run("fork", origin, alternate)
    run("advance-workload", alternate, alt_journal)
    inputs = (origin, left, alternate, left_journal, alt_journal)
    pinned = {path: path.read_bytes() for path in inputs}
    require(pinned[left] != pinned[alternate], "wakeup test requires distinct publications")
    expected = {"scope": "neutral-verified-wakeup-equivalence-v1", "left_intervals": 2,
                "right_intervals": 4, "elapsed_ms": 200, "tick": 4,
                "equivalent_execution_state": True, "same_receipts_required": False}
    args = ("verify-wakeup-equivalence", origin, left_journal, left, alt_journal, alternate)
    require(run(*args) == expected, "packaged verifier did not prove distinct exact schedules")
    wrong = alternate_inputs.replace(b"wakeup-split-alt-03", b"wakeup-split-alt-04")
    alt_journal.write_bytes(wrong)
    refused(*args, diagnostic=b"ordered published receipts")
    require(alt_journal.read_bytes() == wrong, "rejected journal unexpectedly changed")
    alt_journal.write_bytes(alternate_inputs)
    require(all(path.read_bytes() == snapshot for path, snapshot in pinned.items()),
            "detached wakeup verification changed an input")
    return {"elapsed_ms": 200, "tick": 4, "exact_both_journals": True, "read_only": True}


def verify_detached_journal_cursor(root, run, refused, initial, older, published, final):
    # The recipient keeps just the origin, two stopped checkpoints, a
    # separate command journal and its own consumed-command count.
    journal = root / "detached journal with stationary command.workload"
    frontier = root / "detached stationary frontier"
    end = root / "detached continuation with stationary command"
    inputs = b"core-bundle-first-01 125\ncore-bundle-zero-001 0\ncore-bundle-second-01 75\n"
    journal.write_bytes(inputs)
    run("fork", older, frontier)
    zero = run("advance", frontier, "core-bundle-zero-001", "0")
    prefix_tick = zero["result"]["state"]["tick"]
    require(prefix_tick == 2 and zero["result"]["events"] == [],
            "the stationary receipt did not exercise a same-tick boundary")
    run("fork", frontier, end)
    reached = run("advance", end, "core-bundle-second-01", "75")
    require(reached["result"]["state"] == final and end.read_bytes() != published.read_bytes(),
            "equal state should still carry different complete receipt history")
    frozen = {path: path.read_bytes() for path in (initial, older, published, frontier, end, journal)}
    expected = {"verified": True, "prefix_intervals": 2, "prefix_tick": prefix_tick,
                "remaining_intervals": 1, "state": final}
    require(run("verify-journal-prefix", initial, journal, frontier, end, "2") == expected,
            "the packaged command-count cursor did not reconcile the exact journal")
    resumed = run("resume-journal-prefix", initial, journal, frontier, end, "2")
    require(resumed == expected | {"read_only": True, "results": [
        {"key": "core-bundle-second-01", "result": reached["result"]},
    ]}, "the packaged command-count resume did not return only the exact unseen result")
    beginning = run("resume-journal-prefix", initial, journal, initial, end, "0")
    complete = run("resume-journal-prefix", initial, journal, end, end, "3")
    require(beginning == {
        "verified": True, "prefix_intervals": 0, "prefix_tick": 0,
        "remaining_intervals": 3, "state": final, "read_only": True,
        "results": beginning.get("results"),
    } and [row["key"] for row in beginning["results"]] == [
        "core-bundle-first-01", "core-bundle-zero-001", "core-bundle-second-01",
    ] and [row["result"] for row in beginning["results"]][1:] == [zero["result"], reached["result"]]
        and complete == {
            "verified": True, "prefix_intervals": 3, "prefix_tick": final["tick"],
            "remaining_intervals": 0, "state": final, "read_only": True, "results": [],
        }, "packaged command-count resume did not return the full or empty endpoint")
    refused("resume-journal-prefix", initial, journal, older, end, "0",
            diagnostic=b"consumed interval count does not match")
    refused("verify-journal-prefix", initial, journal, older, end, "2",
            diagnostic=b"consumed interval count does not match")
    refused("verify-journal-prefix", initial, journal, frontier, published, "2",
            diagnostic=b"expected a nonempty proper journal prefix and full publication")
    require(all(path.read_bytes() == value for path, value in frozen.items()),
            "detached command-count cursor verification changed an input")
    return {"consumed_intervals": 2, "remaining_intervals": 1, "tick": prefix_tick,
            "same_tick_stale_prefix_refused": True, "read_only": True, "exact_suffix_returned": True,
            "origin_yields_full_and_complete_yields_none": True}


def verify_detached_causal_resume(root, run, refused, older, newer, first, second):
    prefix = root / "recipient saved causal prefix"
    consumed = first["result"]["state"]["tick"]
    suffix = second["result"]["events"]
    require(run("export-causal", older, prefix, "873") == {"stream": 873, "events": consumed},
            "extracted executable did not export the previously consumed prefix")
    files = {path: path.read_bytes() for path in (older, newer, prefix)}
    expected = {"stream": 873, "verified_prefix": consumed,
                "through": second["result"]["state"]["tick"],
                "delivered": len(suffix), "events": suffix}
    require(run("resume-causal-paired-checkpoints", older, newer, "873", str(consumed))
            == expected | {"scope": "neutral-paired-checkpoint-causal-v1"},
            "checkpoint-only resume did not deliver exactly the unseen suffix")
    require(run("resume-causal-prefix-checkpoint", newer, prefix, str(consumed))
            == expected | {"scope": "neutral-checkpoint-causal-prefix-v1"},
            "checkpoint and retained trace did not agree with the exact native suffix")
    refused("resume-causal-paired-checkpoints", older, newer, "873", str(consumed - 1),
            diagnostic=b"consumed tick must match")
    require(all(path.read_bytes() == before for path, before in files.items()),
            "causal resume changed one of its detached inputs")
    return {"consumed_tick": consumed, "new_events": len(suffix),
            "checkpoint_and_trace_agree": True, "read_only": True}


def verify_transactions(root, run, refused, trial, first, second):
    """Use only the extracted CLI, reopening the checkpoint for every command."""
    batched = root / "atomic workload checkpoint"
    fork = root / "separate scenario fork"
    workload = root / "two intervals.workload"
    inputs = b"core-bundle-first-01 125\ncore-bundle-second-01 75\n"
    workload.write_bytes(inputs)
    run("init", batched, "50", "1", "plans/smoke.plan")
    expected = [
        {"key": "core-bundle-first-01", "result": first["result"]},
        {"key": "core-bundle-second-01", "result": second["result"]},
    ]
    completed = run("advance-workload", batched, workload)
    require(completed == {"applied": 2, "replayed": 0, "results": expected}
            and workload.read_bytes() == inputs,
            "packaged atomic workload differs from the original sequential responses")
    authoritative = trial.read_bytes()
    require(batched.read_bytes() == authoritative, "atomic workload bytes differ from two process commits")
    require(run("advance-workload", batched, workload)
            == {"applied": 0, "replayed": 2, "results": expected}
            and batched.read_bytes() == authoritative,
            "packaged workload replay did not reproduce both results without writing")

    state = second["result"]["state"]
    verified = {
        "verified": True, "format": "scenario-checkpoint-envelope-v2",
        "assurance": "complete-clock-and-retained-chain", "complete_clock_history": True,
        "retained_receipts": 2, "retained_successor_transitions": 1,
        "checkpoint_bytes": len(authoritative), "exact_reference_match": None, "state": state,
    }
    require(run("verify", batched) == verified
            and run("verify", batched, trial) == (verified | {"exact_reference_match": True}),
            "packaged read-only verification did not confirm the exact reopened scenario")
    require(run("fork", batched, fork) == state and fork.read_bytes() == authoritative,
            "packaged fork did not publish the exact verified original")
    refused("fork", batched, fork)
    require(fork.read_bytes() == authoritative and trial.read_bytes() == authoritative
            and batched.read_bytes() == authoritative, "reusing the fork path changed a checkpoint")
    advanced_fork = run("advance", fork, "core-bundle-fork-01", "50")
    require(advanced_fork["outcome"] == "applied"
            and advanced_fork["result"]["state"]["tick"] == state["tick"] + 1,
            "the packaged fork did not continue from the verified original")
    diverged = fork.read_bytes()
    require(diverged != authoritative, "fork-only advance failed to produce its own checkpoint")
    refused("verify", batched, fork, diagnostic=b"differ")
    require(fork.read_bytes() == diverged and trial.read_bytes() == authoritative
            and batched.read_bytes() == authoritative,
            "checking a valid divergent reference changed either checkpoint")

    failure_plan = root / "late requirement.plan"
    failure_input = root / "late requirement.workload"
    failure_checkpoint = root / "late requirement checkpoint"
    failure_plan.write_bytes(b"add 0 1\nadd 0 1\nrequire 0 999\n")
    failure_input.write_bytes(b"core-late-first-01 100\ncore-late-second-01 50\n")
    seeded = run("init", failure_checkpoint, "50", "1", failure_plan)
    original = failure_checkpoint.read_bytes()
    refused("advance-workload", failure_checkpoint, failure_input, diagnostic=b"require failed at tick 3")
    require(failure_checkpoint.read_bytes() == original and run("status", failure_checkpoint) == seeded
            and run("verify", failure_checkpoint)["retained_receipts"] == 0,
            "failed packaged workload leaked an intermediate state or receipt")
    failure_input.write_bytes(b"core-late-first-01 100\ncore-late-second-01 0\n")
    retry = run("advance-workload", failure_checkpoint, failure_input)
    require(retry["applied"] == 2 and retry["replayed"] == 0
            and retry["results"][-1]["result"]["state"]["tick"] == 2
            and run("verify", failure_checkpoint)["retained_receipts"] == 2,
            "keys from a rejected workload were not reusable")
    reviewed = root / "reviewed workload live"
    reference = root / "reviewed workload reference"
    candidate = root / "reviewed workload candidate"
    run("init", reviewed, "50", "1", "plans/smoke.plan")
    run("fork", reviewed, reference)
    run("prepare-workload-candidate", reference, workload, candidate)
    first_review = run("retry-reviewed-workload", reviewed, reference, workload, candidate)
    actual = reviewed.read_bytes()
    require(first_review["outcome"] == "published" and actual == authoritative == candidate.read_bytes(),
            "reviewed retry did not publish the exact independently computed checkpoint")
    second_review = run("retry-reviewed-workload", reviewed, reference, workload, candidate)
    require(second_review == first_review | {"outcome": "already-exact"}
            and reviewed.read_bytes() == actual,
            "reviewed retry did not confirm without rewriting after reopen")
    run("advance", reviewed, "core-reviewed-later-01", "0")
    newer = reviewed.read_bytes()
    refused("retry-reviewed-workload", reviewed, reference, workload, candidate, diagnostic=b"StalePublication")
    require(newer != actual and reviewed.read_bytes() == newer,
            "reviewed retry overwrote a newer receipt")
    return {"workload_intervals": 2, "exact_sequential_bytes": True, "exact_reference": True,
            "fork_no_clobber": True, "fork_continued_tick": state["tick"] + 1,
            "late_failure_rolled_back": True, "reviewed_retry_after_reopen": True}


def stage_pinned_archive(archive, expected_sha, extracted, binary_name):
    """Stage only fixed, checksum-verified members from identical pinned bytes."""
    require(SHA256.fullmatch(expected_sha), "expected a lowercase trusted archive SHA-256")
    require(binary_name in {"simumonde-scenario", "simumonde-scenario.exe"},
            "unexpected native binary name")
    require(archive.is_file() and not archive.is_symlink(),
            "recipient archive must be a regular file")
    with archive.open("rb") as source:
        raw = source.read(ARCHIVE_LIMIT + 1)
    require(0 < len(raw) <= ARCHIVE_LIMIT, "recipient archive outside its size bound")
    require(hashlib.sha256(raw).hexdigest() == expected_sha, "archive digest mismatch")
    binary = f"bin/{binary_name}"
    limits = {"QUICKSTART.md": AUX_LIMIT, "plans/smoke.plan": AUX_LIMIT,
              binary: ARCHIVE_LIMIT, "SHA256SUMS": MANIFEST_LIMIT}
    data = {}
    with tarfile.open(fileobj=io.BytesIO(raw), mode="r:") as stream:
        for member in stream:
            name = member.name
            require(name in limits and name not in data and member.type == tarfile.REGTYPE,
                    "archive contains a duplicate or unsupported member")
            require(0 < member.size <= limits[name], "archive member outside its size bound")
            with stream.extractfile(member) as source:
                blob = source.read()
            require(len(blob) == member.size, "truncated archive member")
            data[name] = blob
    require(data.keys() == limits.keys(), "archive is missing a required member")
    manifest = data.pop("SHA256SUMS").decode("ascii")
    sums = {}
    for line in manifest.splitlines():
        checksum, separator, name = line.partition("  ")
        require(separator and SHA256.fullmatch(checksum) and name in data and name not in sums,
                "invalid or duplicate member checksum")
        sums[name] = checksum
    require(sums.keys() == data.keys()
            and all(hashlib.sha256(blob).hexdigest() == sums[name] for name, blob in data.items()),
            "archive member checksum mismatch")
    extracted.mkdir()
    (extracted / "bin").mkdir()
    (extracted / "plans").mkdir()
    for name, blob in data.items():
        dest = extracted / name
        with dest.open("xb") as target:
            target.write(blob)
        dest.chmod(0o700 if name == binary else 0o600)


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

    return accept_archive(archive, sha, args.target, root) | {
        "reproducibility": "same-executable deterministic archive",
    }


def accept_archive(archive, sha, target, root):
    system, _ = native_target(target)
    binary_name = "simumonde-scenario" + (".exe" if system == "Windows" else "")
    extracted = root / "extracted"
    stage_pinned_archive(archive, sha, extracted, binary_name)

    cli = extracted / "bin" / binary_name
    executable_header(cli, target)
    trial = root / "durable scenario file"
    snapshot = root / "causal snapshot"
    verification = root / "second causal snapshot"

    def run(*values):
        return json.loads(subprocess.check_output([cli, *values], cwd=extracted, timeout=8))

    def refused(*values, diagnostic=None):
        failure = subprocess.run([cli, *values], cwd=extracted, capture_output=True, timeout=8)
        require(failure.returncode != 0 and not failure.stdout
                and (diagnostic is None or diagnostic in failure.stderr),
                f"packaged {values[0]} did not refuse the requested input")

    initial = run("init", trial, "50", "1", "plans/smoke.plan")
    require(initial["tick"] == 0 and initial["plan_length"] == 3, "packaged plan did not initialize")
    created = trial.read_bytes()
    origin = root / "detached original checkpoint"
    origin.write_bytes(created)
    reinit = subprocess.run([cli, "init", trial, "50", "1", "plans/smoke.plan"],
                            cwd=extracted, capture_output=True, timeout=8)
    require(reinit.returncode != 0 and not reinit.stdout and trial.read_bytes() == created,
            "extracted scenario initializer did not enforce no-clobber publication")
    first = run("advance", trial, "core-bundle-first-01", "125")
    older = root / "detached consumed checkpoint"
    older.write_bytes(trial.read_bytes())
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
    # A recipient may only have a detached checkpoint, not the producer or its plan.
    recipient = root / "detached recipient checkpoint"
    recipient.write_bytes(live)
    require(run("verify-advance-receipt", recipient, "core-bundle-first-01", "125")
            == {"schema": "simumonde-scenario-advance-receipt-v1", "matched": True},
            "extracted scenario did not confirm the retained exact receipt")
    refused("verify-advance-receipt", recipient, "core-bundle-first-01", "150")
    refused("verify-advance-receipt", recipient, "unknown-receipt", "125")
    require(recipient.read_bytes() == live and trial.read_bytes() == live,
            "receipt inspection changed a checkpoint")
    journal = verify_detached_journal(root, run, refused, origin, recipient, final)
    wakeup = verify_detached_wakeup_equivalence(root, run, refused, origin, recipient)
    journal_cursor = verify_detached_journal_cursor(root, run, refused, origin, older, recipient, final)
    resume = verify_detached_causal_resume(root, run, refused, older, recipient, first, second)
    transactions = verify_transactions(root, run, refused, trial, first, second)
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
            "target": target, "transactions": transactions,
            "detached_receipt_verified_without_write": True,
            "detached_journal": journal,
            "detached_journal_cursor": journal_cursor,
            "detached_wakeup": wakeup,
            "detached_causal_resume": resume,
            "scope": "exact-native-core-scenario-archive"}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    inputs = parser.add_mutually_exclusive_group(required=True)
    inputs.add_argument("--bin-dir", type=Path, help="verify an independently built bundle input")
    inputs.add_argument("--archive", type=Path, help="execute a supplied archive only after verifying its trusted digest")
    parser.add_argument("--expected-sha256", help="independently trusted archive SHA-256, not an adjacent sidecar")
    inputs.add_argument("--build", action="store_true", help="audit and build the actual offline core-only profile")
    parser.add_argument("--target", help="native target; with --build defaults to the pinned Rust host")
    args = parser.parse_args()
    if (args.bin_dir is not None or args.archive is not None) and args.target is None:
        parser.error("--bin-dir and --archive require the native target")
    if (args.archive is not None) != (args.expected_sha256 is not None):
        parser.error("--archive and --expected-sha256 are required together")
    try:
        with tempfile.TemporaryDirectory(prefix="simumonde-core-scenario-bundle-") as directory:
            root = Path(directory)
            if args.archive is not None:
                result = accept_archive(args.archive, args.expected_sha256, args.target, root)
            elif args.build:
                inputs, proof = build_core(args, root)
                result = verify(inputs, root) | {"isolated_build": proof}
            else:
                result = verify(args, root)
    except (OSError, ValueError, KeyError, tarfile.TarError, subprocess.SubprocessError) as error:
        parser.exit(1, f"core scenario bundle verification failed: {error}\n")
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
