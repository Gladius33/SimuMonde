#!/usr/bin/env python3
"""Measure a supplied native simulation executable on GNU/Linux (synthetic only)."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import signal
import statistics
import subprocess
import sys
import tempfile

WORKLOADS = {"passive-respiration": 2, "calculated-scenario": 3}
MAX_REPETITIONS = 1_000_000
MAX_SAMPLES = 15
TIMEOUT_SECONDS = 120
GNU_TIME = Path("/usr/bin/time")
ELF_MACHINE = {3: "i386", 21: "ppc64", 22: "s390", 40: "arm", 62: "x86_64", 183: "aarch64", 243: "riscv"}


def executable_info(path):
    if not path.is_file() or not os.access(path, os.X_OK):
        raise ValueError("binary must be an executable regular file")
    digest = hashlib.sha256()
    with path.open("rb") as file:
        header = file.read(64)
        if len(header) < 52 or header[:4] != b"\x7fELF" or header[4] not in (1, 2):
            raise ValueError("expected a native ELF executable")
        byte_order = {1: "little", 2: "big"}.get(header[5])
        if byte_order is None:
            raise ValueError("unknown ELF byte order")
        target = {
            "machine": ELF_MACHINE.get(int.from_bytes(header[18:20], byte_order), "unknown"),
            "elf_bits": 32 if header[4] == 1 else 64,
            "byte_order": byte_order,
        }
        digest.update(header)
        for block in iter(lambda: file.read(128 * 1024), b""):
            digest.update(block)
    return {"sha256": digest.hexdigest(), "target": target}


def cpu_model():
    try:
        with Path("/proc/cpuinfo").open(encoding="utf-8", errors="replace") as cpuinfo:
            for index, line in enumerate(cpuinfo):
                if index == 256:
                    break
                key, _, model = line.partition(":")
                if key.strip() == "model name":
                    return model.strip()[:256] or None
    except OSError:
        pass
    return None


def strict_binary_report(raw, workload, repetitions):
    prefix = (
        f"schema=1\nworkload={workload}\nrepetitions={repetitions}\n"
        f"observations={repetitions * WORKLOADS[workload]}\nwall_ns="
    ).encode("ascii")
    match = re.fullmatch(re.escape(prefix) + rb"([1-9][0-9]{0,19}|0)\n", raw)
    if not match:
        raise ValueError("unexpected binary benchmark schema, workload, or observation count")
    return int(match[1])


def strict_process_report(raw):
    match = re.fullmatch(rb"([0-9]{1,10})\.([0-9]{2}) ([0-9]{1,10})\.([0-9]{2}) ([0-9]{1,15})\n", raw)
    if not match:
        raise ValueError("unexpected GNU time process report")
    return {
        "process_user_ms": int(match[1]) * 1000 + int(match[2]) * 10,
        "process_system_ms": int(match[3]) * 1000 + int(match[4]) * 10,
        "process_peak_rss_kib": int(match[5]),
    }


def run_command(command):
    with subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                          env=os.environ | {"LC_ALL": "C"}, start_new_session=True) as process:
        try:
            stdout, stderr = process.communicate(timeout=TIMEOUT_SECONDS)
        except subprocess.TimeoutExpired:
            # GNU time is a wrapper: terminating it alone may leave the
            # benchmark child running.
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            process.communicate()
            raise
        return subprocess.CompletedProcess(command, process.returncode, stdout, stderr)


def run_benchmark(path, workload, repetitions, samples, time_binary=GNU_TIME):
    if sys.platform != "linux" or not time_binary.is_file():
        raise ValueError("requires Linux and GNU time (/usr/bin/time by default)")
    version = run_command([time_binary, "--version"])
    if version.returncode or not version.stdout.startswith(b"time (GNU Time) "):
        raise ValueError("expected GNU time")
    info = executable_info(path)
    runs = []
    with tempfile.TemporaryDirectory(prefix="simumonde-medical-benchmark-") as directory:
        timing = Path(directory) / "process.time"
        for _ in range(samples):
            command = [
                time_binary, "-q", "-f", "%U %S %M", "-o", timing,
                path, "benchmark", workload, str(repetitions),
            ]
            if timing.exists():
                timing.unlink()
            result = run_command(command)
            if result.returncode or result.stderr:
                raise ValueError(f"benchmark command failed or emitted diagnostics (exit {result.returncode})")
            with timing.open("rb") as file:
                process = strict_process_report(file.read(128))
            runs.append({
                "binary_wall_ns": strict_binary_report(result.stdout, workload, repetitions),
                **process,
            })
    if executable_info(path) != info:
        raise ValueError("binary changed while measurements were collected")
    return {
        "schema": "simumonde-native-medical-benchmark-v1",
        "scope": "synthetic workload only; not clinical validation or general performance",
        "binary": info,
        "machine": {
            "architecture": platform.machine(),
            "kernel_release": platform.release(),
            "logical_cpus_available": len(os.sched_getaffinity(0)),
            "cpu_model": cpu_model(),
        },
        "workload": workload,
        "repetitions_per_sample": repetitions,
        "observations_per_sample": repetitions * WORKLOADS[workload],
        "samples": runs,
        "median": {key: statistics.median(sample[key] for sample in runs) for key in runs[0]},
    }


def bounded_integer(maximum):
    def parse(text):
        if not re.fullmatch(r"[1-9][0-9]{0,8}", text) or int(text) > maximum:
            raise argparse.ArgumentTypeError(f"expected an integer between 1 and {maximum}")
        return int(text)
    return parse


def main():
    parser = argparse.ArgumentParser(description=__doc__, epilog=(
        "Run only a trusted binary. Wall time is from the workload's internal timer; "
        "GNU time process CPU/RSS includes startup and output. CPU time resolution is 10 ms. "
        "JSON is written locally to stdout; no uploads."
    ))
    parser.add_argument("--binary", type=Path, required=True, help="trusted compiled simulation binary")
    parser.add_argument("--time-binary", type=Path, default=GNU_TIME, help="GNU time (default: /usr/bin/time)")
    parser.add_argument("--workload", choices=WORKLOADS, required=True)
    parser.add_argument("--repetitions", type=bounded_integer(MAX_REPETITIONS), default=1000)
    parser.add_argument("--samples", type=bounded_integer(MAX_SAMPLES), default=5)
    options = parser.parse_args()
    try:
        report = run_benchmark(options.binary.resolve(strict=True), options.workload,
                               options.repetitions, options.samples,
                               options.time_binary.resolve(strict=True))
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        parser.exit(1, f"medical benchmark failed: {error}\n")
    print(json.dumps(report, sort_keys=True, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
