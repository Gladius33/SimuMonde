#!/usr/bin/env python3
"""Verify demand-driven native Pulse steps on one Rust-owned local session."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import math
from pathlib import Path
import select
import struct
import subprocess
from tempfile import TemporaryDirectory
import time

PROFILE = ("male", "35", "1.78", "75")


def need(ok, problem):
    if not ok:
        raise RuntimeError(problem)


def bits(fields):
    return [struct.pack(">d", float(field)) for field in fields]


def run_interactive(rust, pulse, data, profile, work, reject=False):
    with subprocess.Popen([rust, "warm-session", pulse, data, profile], cwd=work,
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE, bufsize=0) as proc:
        try:
            def read_one(timeout):
                with ThreadPoolExecutor(max_workers=1) as pool:
                    pending = pool.submit(proc.stdout.readline, 512)
                    try:
                        line = pending.result(timeout=timeout)
                    except Exception:
                        proc.kill()
                        raise
                need(line.endswith(b"\n"), "missing complete validated receipt")
                return line.decode("ascii").strip("\n").split("\t")

            ready = read_one(140)
            need(ready[:3] == ["simumonde-interactive-warm-session-v1", "pulse-4.4.0", "5e29e5b"]
                 and len(ready) == 4, "wrong native readiness")
            baseline = float(ready[3])
            previous = 0
            samples, times = [], []
            for duration, level in ((1000, "0"), (1000, "0.15"), (8000, "0")):
                need(not select.select([proc.stdout], [], [], 0.10)[0],
                     "native output appeared before a step command")
                end = previous + duration
                started = time.monotonic_ns()
                proc.stdin.write(f"step\t{end}\t{level}\n".encode("ascii"))
                proc.stdin.flush()
                row = read_one(35)
                times.append((time.monotonic_ns() - started) // 1000)
                need(len(row) == 7 and row[:2] == ["step", str(end)] and bits(row[2:3]) == bits((level,)),
                     "wrong step acknowledgment")
                observed_clock = float(row[3])
                need(math.isclose((observed_clock-baseline)*1000, end, rel_tol=0.0, abs_tol=0.00001),
                     "native clock did not reach requested offset")
                previous = round((observed_clock-baseline)*1000)
                samples.append(row)
                if reject:
                    proc.stdin.write(f"step\t{previous}\t0\n".encode("ascii"))
                    proc.stdin.flush()
                    need(proc.wait(timeout=5) != 0 and not proc.stdout.read(512)
                         and b"InvalidWarmPlan" in proc.stderr.read(1024),
                         "stale command emitted an acknowledgment or left the worker active")
                    return baseline, samples, times
            proc.stdin.write(b"quit\n")
            proc.stdin.flush()
            need(read_one(5) == ["complete", "3", "10000"],
                 "missing validated completion acknowledgment")
            need(proc.wait(timeout=5) == 0 and not proc.stdout.read(512) and not proc.stderr.read(1024),
                 "session did not close cleanly")
            return baseline, samples, times
        finally:
            if proc.poll() is None:
                proc.kill()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("pulse_probe", "pulse_data_root", "rust_probe"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    pulse, data, rust = [str(x.resolve(strict=True)) for x in vars(args).values()]
    with TemporaryDirectory() as work:
        source = Path(work, "profile.tsv")
        text = "simumonde-synthetic-warm-session-v1\n" + "\t".join(("profile", *PROFILE)) + "\n"
        source.write_text(text, encoding="ascii")
        program = [pulse, data, *PROFILE, "exercise", "0", "program", "0:0", "1000:0.15",
                   "2000:0", "--", "1000", "2000", "10000"]
        with ThreadPoolExecutor(max_workers=3) as pool:
            separate = pool.submit(subprocess.run, program, cwd=work, capture_output=True,
                                   timeout=145, check=True)
            interactive = pool.submit(run_interactive, rust, pulse, data, str(source), work)
            invalid = pool.submit(run_interactive, rust, pulse, data, str(source), work, True)
            expected = separate.result().stdout.decode("ascii").splitlines()
            baseline, actual, times = interactive.result()
            _, refused, _ = invalid.result()
        need(expected[0] == "pulse-program-v1\t4.4.0\t5e29e5b\t4" and len(expected) == 5,
             "wrong direct program")
        need(bits(expected[1].split("\t")[1:2]) == bits((baseline,)) and len(refused) == 1,
             "direct baseline or guard differs")
        for raw, observed in zip(expected[2:], actual):
            e = raw.split("\t")
            need(e[0] == observed[1] and bits(e[1:]) == bits(observed[3:6]),
                 "interactive tail did not match separately scheduled native run")
        need(source.read_text(encoding="ascii") == text, "input changed")
    print(json.dumps({"scope": "simumonde-native-interactive-warm-owner-v1",
                      "matching_independent_scheduled_rows": 3,
                      "each_command_sent_after_previous_receipt": True,
                      "stale_command_refused_without_step": True,
                      "closed_and_reaped": True,
                      "wall_us_per_waited_step": times, "clinical_validation": False},
                     sort_keys=True))


if __name__ == "__main__":
    main()
