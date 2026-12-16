#!/usr/bin/env python3
"""Measure the standalone deterministic scenario CLI on Linux, without domain modules."""

import argparse
from hashlib import sha256
import json
import math
import os
from pathlib import Path
import platform
import select
import signal
import statistics
import subprocess
import sys
import tempfile
import time

REPO = Path(__file__).resolve().parents[1]
TOOLCHAIN = "1.100.1"
BASELINE_CHUNK = 32
TICK_MS = 25
SEED = "3701"
PLAN = (
    "set 0 1\ndraw 1 257\nadd 0 6\nmul 0 3\n"
    "require 0 21\nadd 2 1\ndraw 3 999\nmul 2 1\n"
)
INTERVALS = (20, 55, 0, 75, 21, 80, 40, 9)
PROCESS_TIMEOUT_SECONDS = 15
MAX_TIMED_CALLS = 6000
MAX_OUTPUT = 128 * 1024


def native(binary, *arguments):
    """Use wait4 for CPU and the post-exec native process's Linux VmHWM for RSS."""
    import fcntl
    with tempfile.TemporaryFile() as errors:
        # Fill the output pipe before launching. The CLI has exactly one final
        # response, emitted after publication: a child blocked writing that
        # response has completed the workload and cannot exit before VmHWM is
        # sampled. wait4.ru_maxrss can include the pre-exec Python high-water
        # mark, which would mask variation in these small native processes.
        read_fd, write_fd = os.pipe()
        try:
            capacity = fcntl.fcntl(write_fd, fcntl.F_GETPIPE_SZ)
            if not 1024 <= capacity <= 1024 * 1024:
                raise ValueError("unexpected Linux pipe capacity")
            filled = 0
            while filled < capacity:
                filled += os.write(write_fd, bytes(capacity - filled))
            argv = [os.fspath(binary), *map(os.fspath, arguments)]
            actions = [
                (os.POSIX_SPAWN_OPEN, 0, "/dev/null", os.O_RDONLY, 0),
                (os.POSIX_SPAWN_DUP2, write_fd, 1),
                (os.POSIX_SPAWN_DUP2, errors.fileno(), 2),
            ]
            start = time.monotonic_ns()
            deadline = start + PROCESS_TIMEOUT_SECONDS * 1_000_000_000
            pid = os.posix_spawn(argv[0], argv, os.environ, file_actions=actions)
            finished = False
            try:
                os.close(write_fd)
                write_fd = None
                proc = Path("/proc") / str(pid)
                while True:
                    waited, status, usage = os.wait4(pid, os.WNOHANG)
                    if waited == pid:
                        finished = True
                        errors.seek(0)
                        raise ValueError(f"native child exited before final measurement: {errors.read(MAX_OUTPUT)!r}")
                    if time.monotonic_ns() >= deadline:
                        raise ValueError(f"native final response or Linux pipe wait was not observable: {arguments[0]}")
                    try:
                        reason = (proc / "wchan").read_text(encoding="ascii").strip()
                        is_native = (proc / "exe").readlink() == binary
                        if is_native and reason in ("pipe_write", "anon_pipe_write"):
                            peak = None
                            for row in (proc / "status").read_text(encoding="ascii").splitlines():
                                if row.startswith("VmHWM:"):
                                    _, value, unit = row.split()
                                    if unit == "kB":
                                        peak = int(value)
                                    break
                            if peak is None or peak <= 0:
                                raise ValueError("the completed native process did not expose a valid VmHWM")
                            break
                    except FileNotFoundError:
                        # The child may be between spawn and exec, or exiting
                        # with an error; wait4 will report it on the next pass.
                        pass
                    time.sleep(0.0005)

                collected = bytearray()
                while True:
                    remaining_s = (deadline - time.monotonic_ns()) / 1e9
                    if remaining_s <= 0 or not select.select([read_fd], [], [], remaining_s)[0]:
                        raise ValueError(f"native scenario response timed out: {arguments[0]}")
                    raw = os.read(read_fd, 64 * 1024)
                    if not raw:
                        break
                    collected.extend(raw)
                    if len(collected) > capacity + MAX_OUTPUT:
                        raise ValueError("unexpected oversized scenario output")
                _, status, usage = os.wait4(pid, 0)
                finished = True
                elapsed_ns = time.monotonic_ns() - start
            finally:
                if not finished:
                    try:
                        os.kill(pid, signal.SIGKILL)
                    except ProcessLookupError:
                        pass
                    os.wait4(pid, 0)
            if os.waitstatus_to_exitcode(status):
                errors.seek(0)
                raise ValueError(f"native scenario command failed: {errors.read(MAX_OUTPUT)!r}")
        finally:
            os.close(read_fd)
            if write_fd is not None:
                os.close(write_fd)

    if len(collected) <= capacity or any(collected[:capacity]):
        raise ValueError("the bounded response did not follow its untouched pipe guard")
    cpu_ms = 1000 * (usage.ru_utime + usage.ru_stime)
    if not math.isfinite(cpu_ms) or cpu_ms < 0:
        raise ValueError("Linux did not report valid per-child CPU usage")
    return json.loads(collected[capacity:]), {
        "cpu_ms": cpu_ms,
        "wall_ms": elapsed_ns / 1e6,
        "peak_rss_kib": peak,
    }


def build(work):
    target = work / "cargo-target"
    rustc = subprocess.check_output(
        ["rustup", "run", TOOLCHAIN, "rustc", "-Vv"], cwd=REPO, text=True, timeout=15,
    )
    cargo = subprocess.check_output(
        ["rustup", "run", TOOLCHAIN, "cargo", "--version"], cwd=REPO, text=True, timeout=15,
    ).strip()
    metadata = dict(
        row.split(": ", 1) for row in rustc.splitlines() if ": " in row
    )
    command = [
        "rustup", "run", TOOLCHAIN, "cargo", "build", "--locked", "--offline",
        "--release", "-p", "simumonde-core", "--no-default-features",
        "--bin", "simumonde-scenario", "--target-dir", str(target),
    ]
    # Force the actual host target independent of Cargo configuration.
    host = metadata["host"]
    if "-linux-" not in host:
        raise ValueError("expected an installed Linux host Rust target")
    command.extend(["--target", host])
    subprocess.run(command, cwd=REPO, check=True, stdout=sys.stderr, timeout=120)
    binary = target / host / "release" / "simumonde-scenario"
    return binary, {
        "rustc": rustc.splitlines()[0],
        "rustc_commit": metadata["commit-hash"],
        "cargo": cargo,
        "target": host,
        "binary_sha256": sha256(binary.read_bytes()).hexdigest(),
        "binary_bytes": binary.stat().st_size,
        "command": ["<temporary-target>" if part == str(target) else part for part in command],
        "source_revision": revision(),
        "clean_checkout": clean_checkout(),
    }


def git(*arguments):
    try:
        return subprocess.check_output(
            ["git", *arguments], cwd=REPO, text=True, stderr=subprocess.DEVNULL, timeout=5,
        ).strip()
    except (OSError, subprocess.SubprocessError):
        return None


def revision():
    return git("rev-parse", "--verify", "HEAD")


def clean_checkout():
    status = git("status", "--porcelain")
    return None if status is None else status == ""


def machine():
    label = None
    with Path("/proc/cpuinfo").open(encoding="utf-8", errors="replace") as source:
        for line in source.read(64 * 1024).splitlines():
            key, colon, value = line.partition(":")
            if colon and key.strip() in ("model name", "Hardware", "uarch"):
                label = value.strip()
                break
    return {
        "system": platform.system(),
        "kernel": platform.release(),
        "architecture": platform.machine(),
        "cpu_model": label,
        "allowed_logical_cpus": len(os.sched_getaffinity(0)),
        "python": platform.python_version(),
    }


def intervals(count):
    return [INTERVALS[i % len(INTERVALS)] for i in range(count)]


def batches(count, chunk, handoff_at=None):
    """Split at the exact handoff even if it is not at a normal batch boundary."""
    boundaries = (0, count) if handoff_at is None else (0, handoff_at, count)
    for lower, upper in zip(boundaries, boundaries[1:]):
        for pos in range(lower, upper, chunk):
            yield pos, min(pos + chunk, upper)


def receipt_key(index):
    return f"measure-interval-{index:05}"


def file_identity(path):
    observed = path.stat()
    return (observed.st_dev, observed.st_ino, observed.st_size,
            observed.st_mtime_ns, observed.st_ctime_ns)


def execute(binary, root, values, chunk, plan, handoff_at=None):
    root.mkdir()
    checkpoint = root / "state.bin"
    _, init = native(binary, "init", checkpoint, str(TICK_MS), SEED, plan)
    input_path = root / "intervals.txt"
    measurements = []
    handoff = None
    source = None
    last_receipt = None
    for pos, end in batches(len(values), chunk, handoff_at):
        if pos == handoff_at:
            source = checkpoint
            source_identity = file_identity(source)
            prefix_bytes = source.read_bytes()
            receiver = root / "receiver"
            receiver.mkdir()
            checkpoint = receiver / "state.bin"
            start, fork_metrics = native(binary, "fork", source, checkpoint)
            ticks, debt = divmod(sum(values[:pos]), TICK_MS)
            if (start["tick"] != ticks or start["debt_ms"] != debt
                    or start != last_receipt["result"]["state"]
                    or checkpoint.read_bytes() != prefix_bytes
                    or source.read_bytes() != prefix_bytes
                    or file_identity(source) != source_identity
                    or source.samefile(checkpoint)):
                raise ValueError("native handoff did not reproduce the exact independent prefix")
            receiver_identity = file_identity(checkpoint)
            retry, retry_metrics = native(
                binary, "advance", checkpoint, receipt_key(pos - 1), str(values[pos - 1]),
            )
            if (retry != {"outcome": "replayed", "result": last_receipt["result"]}
                    or checkpoint.read_bytes() != prefix_bytes
                    or file_identity(checkpoint) != receiver_identity):
                raise ValueError("native handoff did not retain the last receipt without rewriting")
            handoff = {
                "prefix_intervals": pos,
                "prefix_tick": ticks,
                "prefix_debt_ms": debt,
                "prefix_sha256": sha256(prefix_bytes).hexdigest(),
                "prefix_bytes": len(prefix_bytes),
                "fork": fork_metrics,
                "receipt_retry": retry_metrics,
                "exact_unchanged_retry": True,
            }
        group = values[pos:end]
        input_path.write_text(
            "".join(f"{receipt_key(pos+i)} {elapsed}\n" for i, elapsed in enumerate(group)),
            encoding="ascii",
        )
        response, observed = native(binary, "advance-workload", checkpoint, input_path)
        if (response["applied"] != len(group) or response["replayed"] != 0
                or len(response["results"]) != len(group)):
            raise ValueError("scenario did not apply exactly its bounded interval workload")
        last_receipt = response["results"][-1]
        if (last_receipt["key"] != receipt_key(end - 1)
                or last_receipt["result"]["elapsed_ms"] != values[end - 1]):
            raise ValueError("scenario returned an unexpected last receipt")
        measurements.append(observed)
    if source is not None:
        if source.read_bytes() != prefix_bytes or file_identity(source) != source_identity:
            raise ValueError("advancing the native receiver modified its source prefix")
        handoff["source_unchanged_after_resume"] = True
    metrics = {
        "init": init,
        "advances": {
            "processes": len(measurements),
            "cpu_ms": sum(item["cpu_ms"] for item in measurements),
            "wall_ms": sum(item["wall_ms"] for item in measurements),
            "peak_rss_kib": max(item["peak_rss_kib"] for item in measurements),
        },
    }

    if handoff is not None:
        metrics["handoff"] = handoff
    return checkpoint, metrics


def series(binary, root, count, chunk, repeats, plan, handoff_at=None):
    values = intervals(count)
    expected_ticks, expected_debt = divmod(sum(values), TICK_MS)
    records = []
    identity = None
    for repeat in range(repeats + 1):
        split, split_metrics = execute(
            binary, root / f"{count}-{repeat}-split", values, chunk, plan, handoff_at,
        )
        baseline, baseline_metrics = execute(
            binary, root / f"{count}-{repeat}-baseline", values, BASELINE_CHUNK, plan,
        )
        verified, reopen_metrics = native(binary, "verify", split, baseline)
        if (verified["verified"] is not True or verified["exact_reference_match"] is not True
                or verified["state"]["tick"] != expected_ticks
                or verified["state"]["debt_ms"] != expected_debt
                or verified["retained_receipts"] != count):
            raise ValueError("offline verification did not match the computed workload")
        contents = split.read_bytes()
        if contents != baseline.read_bytes():
            raise ValueError("split and baseline scenario bytes differ")
        known = (len(contents), sha256(contents).hexdigest())
        if identity is not None and known != identity:
            raise ValueError("scenario checkpoint changed between repetitions")
        identity = known
        if repeat:  # discard precisely one warm-up pair per size
            records.append({
                "split": split_metrics,
                "baseline": baseline_metrics,
                "verify_exact": reopen_metrics,
            })
    return {
        "intervals": count,
        "expected_ticks": expected_ticks,
        "expected_debt_ms": expected_debt,
        "checkpoint_bytes": identity[0],
        "checkpoint_sha256": identity[1],
        "baseline_byte_identical": True,
        "samples": records,
        "split_advance_summary": {
            field: summarize([item["split"]["advances"][field] for item in records])
            for field in ("cpu_ms", "wall_ms", "peak_rss_kib")
        },
    }


def summarize(values):
    ordered = sorted(values)
    return {
        "median": round(statistics.median(ordered), 3),
        "p95_nearest_rank": round(ordered[math.ceil(0.95 * len(values)) - 1], 3),
        "max": round(ordered[-1], 3),
    }


def bounded(low, high):
    def convert(raw):
        try:
            value = int(raw)
        except ValueError as error:
            raise argparse.ArgumentTypeError("expected an integer") from error
        if not low <= value <= high:
            raise argparse.ArgumentTypeError(f"expected a value in {low}–{high}")
        return value
    return convert


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--intervals", type=bounded(2, 1024), nargs="+", default=[64, 512])
    parser.add_argument("--chunk", type=bounded(1, 16), default=8, help="intervals per split restart")
    parser.add_argument(
        "--handoff-at", type=bounded(1, 1023),
        help="fork exactly after this many intervals, then retry and resume in a new directory",
    )
    parser.add_argument("--repeats", type=bounded(1, 15), default=5, help="measured pairs per size")
    args = parser.parse_args()
    if sys.platform != "linux" or not hasattr(os, "wait4") or not hasattr(os, "posix_spawn"):
        parser.error("this benchmark requires Linux posix_spawn/wait4 and procfs")
    if len(args.intervals) > 3 or len(set(args.intervals)) != len(args.intervals):
        parser.error("specify at most three distinct workload sizes")
    if any(size <= args.chunk for size in args.intervals):
        parser.error("every workload must run at least two split processes")
    if args.handoff_at is not None and any(size <= args.handoff_at for size in args.intervals):
        parser.error("handoff must leave at least one interval after it in every workload")
    calls = (args.repeats + 1) * sum(
        3 + sum(1 for _ in batches(size, args.chunk, args.handoff_at))
        + math.ceil(size / BASELINE_CHUNK) + 2 * (args.handoff_at is not None)
        for size in args.intervals
    )
    if calls > MAX_TIMED_CALLS:
        parser.error("requested benchmark exceeds 6000 timed child processes")
    try:
        host = machine()
        with tempfile.TemporaryDirectory(prefix="simumonde-scenario-bench-") as directory:
            root = Path(directory)
            binary, build_record = build(root)
            plan = root / "scenario.plan"
            plan.write_text(PLAN, encoding="ascii")
            report = {
                "scope": "standalone deterministic Rust scenario only",
                "machine": host,
                "build": build_record,
                "workload": {
                    "tick_ms": TICK_MS,
                    "seed": int(SEED),
                    "instructions": len(PLAN.splitlines()),
                    "plan_sha256": sha256(PLAN.encode("ascii")).hexdigest(),
                    "interval_pattern_ms": INTERVALS,
                    "split_chunk": args.chunk,
                    "handoff_at": args.handoff_at,
                    "baseline_chunk": BASELINE_CHUNK,
                    "measured_repeats": args.repeats,
                    "discarded_warmups_per_size": 1,
                },
                "results": [series(binary, root, n, args.chunk, args.repeats, plan, args.handoff_at)
                            for n in args.intervals],
            }
    except (OSError, ValueError, KeyError, subprocess.SubprocessError) as error:
        parser.exit(1, f"scenario benchmark failed: {error}\n")
    print(json.dumps(report, sort_keys=True))


if __name__ == "__main__":
    main()
