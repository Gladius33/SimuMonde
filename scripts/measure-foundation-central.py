#!/usr/bin/env python3
"""Measure the bounded joined Central foundation workload on Linux."""
import argparse
import json
import math
from pathlib import Path
import platform
import resource
import statistics
import subprocess
import time

COUNTS = (250, 1_000)
REPEATS = 12
P95_CPU_BUDGET_MS = 250
PEAK_BUDGET_KIB = 64 * 1024
FIELDS = (
    "cpu_ms", "wall_ms", "peak_kib", "reopen_ms",
)
TIMEOUT = 15


def children_cpu_ms():
    usage = resource.getrusage(resource.RUSAGE_CHILDREN)
    return 1000 * (usage.ru_utime + usage.ru_stime)


def run(binary, residents):
    start_cpu = children_cpu_ms()
    start_wall = time.monotonic_ns()
    result = subprocess.run([binary, str(residents)], check=True,
                            capture_output=True, text=True, timeout=TIMEOUT)
    ended_cpu = children_cpu_ms()
    wall_ms = (time.monotonic_ns() - start_wall) / 1e6
    row = dict(token.split("=", 1) for token in result.stdout.split())
    if (row["residents"], row["ticks"], row["sales"]) != (str(residents), "120", "8"):
        raise ValueError(f"unexpected scenario output: {result.stdout!r}")
    row.update(cpu_ms=ended_cpu-start_cpu, wall_ms=wall_ms)
    if any(not math.isfinite(float(row[k])) or float(row[k]) < 0 for k in FIELDS):
        raise ValueError("invalid measured value")
    if float(row["peak_kib"]) <= 0:
        raise ValueError("the child did not report its Linux VmHWM")
    return row


def summary(rows, field):
    values = sorted(float(row[field]) for row in rows)
    return {"median": round(statistics.median(values), 3),
            "p95_nearest_rank": round(values[math.ceil(0.95 * len(values))-1], 3),
            "max": round(values[-1], 3)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, help="already-built release example")
    args = parser.parse_args()
    if platform.system() != "Linux":
        parser.error("this measurement uses Linux VmHWM")
    binary = args.binary.resolve(strict=True)
    records = {size: [] for size in COUNTS}
    for size in COUNTS:
        run(binary, size)  # discard one warm-up per population
    for _ in range(REPEATS):
        for size in COUNTS:
            records[size].append(run(binary, size))
    budget_pass = True
    reports = []
    for size, rows in records.items():
        identical = {(r["checkpoint_bytes"], r["digest"]) for r in rows}
        if len(identical) != 1:
            raise ValueError("non-deterministic checkpoint evidence")
        checkpoint_bytes, digest = identical.pop()
        stats = {field: summary(rows, field) for field in FIELDS}
        passed = (stats["cpu_ms"]["p95_nearest_rank"] <= P95_CPU_BUDGET_MS
                  and stats["peak_kib"]["max"] <= PEAK_BUDGET_KIB)
        budget_pass &= passed
        reports.append({"population": size, "checkpoint_bytes": int(checkpoint_bytes),
                        "final_digest": digest, "sales": 8, "stats": stats,
                        "budget_pass": passed})
    print(json.dumps({"scope": "bounded synthetic Central, not the complete World",
                      "architecture": platform.machine(), "repetitions": REPEATS,
                      "ticks_before": 60, "ticks_after": 60, "control_continuation_ticks": 60,
                      "p95_cpu_budget_ms": P95_CPU_BUDGET_MS,
                      "peak_budget_kib": PEAK_BUDGET_KIB, "reports": reports},
                     ensure_ascii=False))
    return 0 if budget_pass else 1


if __name__ == "__main__":
    raise SystemExit(main())
