#!/usr/bin/env python3
"""Compare the two isolated P01 CLI fixtures with analytic synthetic references."""

import argparse
from decimal import Decimal, localcontext
import json
import math
from pathlib import Path
import re
import subprocess

ABS_TOL = 1e-12
REL_TOL = 1e-12
VALID_NUMBER = re.compile(r"-?(?:0|[1-9][0-9]*)(?:\.[0-9]+)?(?:[eE][+-]?[0-9]+)?\Z")
COLUMNS = {
    "passive-respiration": (
        "elapsed_ms", "airway_pressure_cmh2o", "volume_excursion_l",
        "alveolar_pressure_cmh2o", "displacement_l", "average_flow_l_per_s",
        "final_flow_l_per_s",
    ),
    "arterial-reservoir": (
        "elapsed_ms", "inflow_ml_per_s", "excess_volume_ml",
        "relative_pressure_mmhg", "upstream_pressure_mmhg", "outflow_ml_per_s",
        "entered_ml", "exited_ml",
    ),
}


def reference_cases():
    # Evaluate independent analytic expressions in high precision, using
    # 2**(-interval) because the synthetic time constant is set by a 1 s
    # half-life. Do not import Rust constants/formatted observations.
    with localcontext() as context:
        context.prec = 50
        ln2 = Decimal(2).ln()
        dt = Decimal(1)
        attenuation = Decimal(2) ** -dt
        compliance = Decimal(2)
        reference_pressure = Decimal(1)
        initial = Decimal(8)
        respiration = []
        volume = initial
        for elapsed, airway in [(1000, Decimal(4)), (2000, Decimal(0))]:
            target = compliance * airway
            end = target + (volume - target) * attenuation
            displacement = end - volume
            final_flow = (target - end) * ln2
            respiration.append((elapsed, airway, end, end / compliance, displacement,
                                displacement / dt, final_flow))
            volume = end

        reservoir = []
        volume = initial
        for elapsed, inflow in [(1000, initial * ln2), (2000, Decimal(0))]:
            equilibrium = inflow / ln2
            end = equilibrium + (volume - equilibrium) * attenuation
            relative = end / compliance
            entered = inflow * dt
            exited = volume + entered - end  # Integral via exact volume balance.
            reservoir.append((elapsed, inflow, end, relative, reference_pressure + relative,
                              end * ln2, entered, exited))
            volume = end
    return {"passive-respiration": respiration, "arterial-reservoir": reservoir}


def assert_report(workload, stdout, expected):
    cols = COLUMNS[workload]
    raw = stdout.decode("ascii")
    lines = raw.split("\n")
    header = ["schema=1", f"fixture={workload}", "intended_use=fictional-simulation", "\t".join(cols)]
    if not raw.endswith("\n") or len(lines) != 7 or lines[:4] != header:
        raise ValueError(f"{workload}: unexpected schema, columns, or row count")
    observed = []
    for line, reference in zip(lines[4:6], expected):
        fields = line.split("\t")
        elapsed = reference[0]
        if len(fields) != len(cols) or fields[0] != str(elapsed):
            raise ValueError(f"{workload}: invalid columns or timestamp, expected {elapsed} ms")
        numbers = []
        for field, column, target in zip(fields[1:], cols[1:], reference[1:]):
            if len(field) > 40 or not VALID_NUMBER.fullmatch(field):
                raise ValueError(f"{workload} at {elapsed} ms: invalid numeric field {column}")
            got, want = float(field), float(target)
            if not math.isfinite(got) or not math.isclose(got, want, abs_tol=ABS_TOL, rel_tol=REL_TOL):
                raise ValueError(f"{workload} at {elapsed} ms: {column} observed {got!r}, expected {want!r}")
            numbers.append(got)
        observed.append(dict(zip(cols, [elapsed, *numbers])))
    return observed


def verify(binary):
    records = {}
    for workload, expected in reference_cases().items():
        result = subprocess.run([binary, workload], capture_output=True, timeout=15, check=True)
        if result.stderr:
            raise ValueError(f"{workload}: unexpected diagnostic on stderr")
        observed = assert_report(workload, result.stdout, expected)
        records[workload] = {
            "expected": [
                dict(zip(COLUMNS[workload], [row[0], *(float(value) for value in row[1:])]))
                for row in expected
            ],
            "observed": observed,
        }
    return {
        "schema": "simumonde-p01-analytic-verification-v1",
        "scope": "two fixed synthetic cases; not clinical validation",
        "absolute_tolerance": ABS_TOL,
        "relative_tolerance": REL_TOL,
        "comparisons": sum(len(COLUMNS[name]) * 2 for name in records),
        "fixtures": records,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path, help="trusted compiled simumonde-medical executable")
    options = parser.parse_args()
    try:
        evidence = verify(options.binary.resolve(strict=True))
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        parser.exit(1, f"analytic verification failed: {error}\n")
    print(json.dumps(evidence, indent=2, sort_keys=True, allow_nan=False))


if __name__ == "__main__":
    main()
