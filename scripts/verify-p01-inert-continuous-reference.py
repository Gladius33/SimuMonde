#!/usr/bin/env python3
"""Compare a trusted local P01 binary to a scoped independent engineering oracle.

This runner intentionally executes the supplied binary. Verify its provenance
and integrity separately. The cases are fictional symmetric linear mechanics
with one inert scalar, not physiological calibration or a convergence guarantee.
"""

import argparse
import json
import math
import os
from pathlib import Path
import subprocess
import tempfile


HEADER = (
    "p01-reciprocal-program-v1\n"
    "duration_ms\tairway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s\n"
)
CASES = (
    ((1001, 0.0, 0.0, 0.0, 1.0), (799, 1.0, 0.0, 0.0, 0.0)),
    ((701, 0.8, 0.0, 1.0, 0.25), (911, 0.25, 0.0, 0.0, 1.5)),
    ((640, -0.2, 0.01, -4.0, 0.8), (641, 0.8, -0.01, 2.0, 0.2)),
    ((1050, 1.1, 0.0, 0.0, 0.1), (503, 0.65, 0.0, -6.0, 0.0)),
    ((599, 0.2, 0.01, 12.0, 1.3), (950, 0.3, 0.0, -2.0, 1.0)),
    ((560, 0.0, 0.0, 0.0, 0.0), (821, 0.5, 0.0, 0.0, 3.2)),
)
COUNTS = (1, 8, 32, 64)


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def derivatives(state, phase):
    # v: excursion of one of two identical air regions; a: liquid volume
    # at A; x: inert amount at A. The other stocks close by difference.
    v, a, x = state
    _, imposed_air, muscle, external_b, returned = phase
    require(0 < a < 200 and -1e-8 <= x <= 99 + 1e-8, "reference left the declared stock domain")
    wall = muscle + (2 * v + (a - 99) / 1000) / 2
    passive = (2 * a - 200 + 98.0665 * wall - external_b) / 2
    return (
        imposed_air - v - wall,
        returned - passive,
        -max(passive, 0) * x / a + (max(-passive, 0) + returned) * (99 - x) / (200 - a),
    )


def plus(state, slope, factor):
    return tuple(a + factor * b for a, b in zip(state, slope, strict=True))


def continuous_reference(phases, steps_per_phase):
    state = (0.0, 99.0, 99.0)
    for phase in phases:
        dt = phase[0] / (1000 * steps_per_phase)
        for _ in range(steps_per_phase):
            k1 = derivatives(state, phase)
            k2 = derivatives(plus(state, k1, dt / 2), phase)
            k3 = derivatives(plus(state, k2, dt / 2), phase)
            k4 = derivatives(plus(state, k3, dt), phase)
            slope = tuple((a + 2 * b + 2 * c + d) / 6 for a, b, c, d in zip(k1, k2, k3, k4, strict=True))
            state = plus(state, slope, dt)
    return 2 * state[0], state[1], state[2]


def native_endpoint(binary, directory, phases, count):
    source = HEADER + "".join(
        "\t".join(map(str, (dt * (j + 1) // count - dt * j // count, *rest))) + "\n"
        for dt, *rest in phases for j in range(count)
    )
    child = subprocess.run(
        (binary, "reciprocal-inert-run"), input=source.encode("ascii"), capture_output=True,
        cwd=directory, env=dict(os.environ, PATH=str(directory / "no-tools")), timeout=30, check=False,
    )
    require(child.returncode == 0, "native authored trial failed")
    lines = child.stdout.decode("ascii").splitlines()
    require(len(lines) == 6 + 2 * count and lines[3] == "clinical_use=unsupported",
            "unexpected native trace shape or scope")
    columns = list(map(float, lines[-1].split("\t")))
    require(
        len(columns) == 19 and all(map(math.isfinite, columns)) and columns[1] == sum(p[0] for p in phases)
        and abs(columns[9] + columns[10] - 200) <= 1e-12
        and abs(columns[17] + columns[18] - 99) <= 1e-12,
        "unexpected native frontier or stock balance",
    )
    return columns[8], columns[9], columns[17]


def discrepancies(one, other):
    return [abs(a - b) for a, b in zip(one, other, strict=True)]


def verify(binary, directory):
    results = []
    for index, phases in enumerate(CASES):
        reference = continuous_reference(phases, 16384)
        refinements = discrepancies(reference, continuous_reference(phases, 8192))
        require(max(refinements) <= 2e-6, f"reference mesh disagreement in case {index}")
        errors = {
            str(count): discrepancies(native_endpoint(binary, directory, phases, count), reference)
            for count in COUNTS
        }
        results.append({
            "case": index, "fictional_phases": phases, "continuous_reference": reference,
            "reference_mesh_discrepancy": refinements, "native_absolute_discrepancies": errors,
        })
    maximum = {
        str(n): [max(s["native_absolute_discrepancies"][str(n)][i] for s in results) for i in range(3)]
        for n in COUNTS
    }
    require(all(b < a for a, b in zip(maximum["1"], maximum["64"], strict=True)),
            "finest measured grid did not reduce aggregate maximum endpoint discrepancies")
    return {
        "schema": "simumonde-p01-inert-continuous-reference-v1", "verified": True,
        "scope": "six fixed fictional symmetric trials; observed numerical trends only",
        "coordinates": ["total-air-excursion", "liquid-a", "inert-a"],
        "units": ["L", "mL", "arbitrary"], "reference_rk4_steps_per_phase": [8192, 16384],
        "maxima_by_native_subdivisions": maximum, "cases": results,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    args = parser.parse_args()
    try:
        binary = args.binary.resolve(strict=True)
        require(binary.is_file(), "expected an explicit regular native binary")
        with tempfile.TemporaryDirectory(prefix="simumonde-p01-inert-reference-") as raw:
            report = verify(binary, Path(raw))
    except (OSError, ValueError, UnicodeError, subprocess.SubprocessError) as error:
        parser.exit(1, f"fictional inert benchmark failed: {error}\n")
    print(json.dumps(report, sort_keys=True, allow_nan=False))


if __name__ == "__main__":
    main()
