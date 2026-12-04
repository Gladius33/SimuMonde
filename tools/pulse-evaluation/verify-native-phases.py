#!/usr/bin/env python3
"""Measure initialization and two continuous native advances on a fictional fixture."""
import argparse
import json
import math
import os
from pathlib import Path
import platform
import statistics
import subprocess
from tempfile import TemporaryDirectory

SCENARIO = (
    b"simumonde-synthetic-scenario-v1\nprofile\tmale\t35\t1.78\t75\n"
    b"request\texercise\t0.15\t10000\n"
)
COLUMNS = ("setup", "initialize", "control", "first_advance", "second_advance")


def measure(rust, adapter, prefix, executable, data, scenario, work):
    result = subprocess.run(
        [rust, *prefix, "profile-native-phases", executable, data, scenario],
        cwd=work, capture_output=True, timeout=145, check=True
    )
    fields = result.stdout.decode("ascii").strip("\n").split("\t")
    if len(fields) != 13 or fields[0] != "simumonde-native-phase-profile-v1" or fields[1] != adapter:
        raise RuntimeError("wrong native phase identity or protocol")
    step = int(fields[4])
    phases = dict(zip(COLUMNS, map(int, fields[5:10])))
    clock = [float(field) for field in fields[10:]]
    if step != 10000 or not all(math.isclose(b - a, 10.0, rel_tol=0.0, abs_tol=1e-8)
                                for a, b in zip(clock, clock[1:])):
        raise RuntimeError("invalid native step clock")
    if phases["initialize"] <= 0 or any(phases[key] <= 0 for key in COLUMNS[-2:]):
        raise RuntimeError("expected measured initialization and live advances")
    return {"version": fields[2], "revision": fields[3], "microseconds": phases, "native_clock_seconds": clock}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("pulse_probe", "pulse_data_root", "biogears_probe", "rust_probe"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--repeats", type=int, default=3, choices=(1, 2, 3))
    args = parser.parse_args()
    pulse, data, bio, rust = [str(x.resolve(strict=True)) for x in
                              (args.pulse_probe, args.pulse_data_root, args.biogears_probe, args.rust_probe)]
    values = {"pulse-4.4.0": [], "biogears-8.2.0": []}
    with TemporaryDirectory() as work:
        source = Path(work, "timed-fixture.tsv")
        source.write_bytes(SCENARIO)
        for _ in range(args.repeats):
            values["pulse-4.4.0"].append(measure(rust, "pulse-4.4.0", [], pulse, data, source, work))
            values["biogears-8.2.0"].append(measure(rust, "biogears-8.2.0", ["biogears"], bio, work, source, work))
        if source.read_bytes() != SCENARIO or list(Path(work).iterdir()) != [source]:
            raise RuntimeError("timing fixture left artifacts or changed input")
    summary = {
        provider: {phase: statistics.median(row["microseconds"][phase] for row in samples)
                   for phase in COLUMNS}
        for provider, samples in values.items()
    }
    cpu = next((line.split(":", 1)[1].strip() for line in Path("/proc/cpuinfo").read_text().splitlines()
                if line.startswith("model name")), None)
    print(json.dumps({"scope": "native-initialization-and-two-live-advances-v1",
                      "host_cpu": cpu, "host_os": platform.system(), "host_release": platform.release(),
                      "affinity_cpus": len(os.sched_getaffinity(0)), "repetitions": args.repeats,
                      "simulated_seconds_per_advance": 10, "median_microseconds": summary,
                      "measurements": values, "clinical_validation": False},
                     sort_keys=True))


if __name__ == "__main__":
    main()
