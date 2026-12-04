#!/usr/bin/env python3
"""Verify the synthetic coupled-feedback CLI against a Decimal reference."""

import argparse
from decimal import Decimal, localcontext
import json
from pathlib import Path
import re
import subprocess

ABS_TOL = Decimal("1e-12")
REL_TOL = Decimal("1e-12")
NUMBER = re.compile(r"-?(?:0|[1-9][0-9]*)(?:\.[0-9]+)?(?:[eE][+-]?[0-9]+)?\Z")
COLUMNS = (
    "branch", "elapsed_ms", "disturbance_cmh2o", "command_cmh2o", "air_excursion_l",
    "transfer_direction", "transfer_nmol", "air_nmol", "fluid_nmol", "total_nmol",
)
HEAD = (
    "schema=1", "fixture=coupled-feedback", "intended_use=fictional-simulation",
    "subject=sim-adult-demo-01", "\t".join(COLUMNS),
)
DECIMAL_FIELDS = {2, 3, 4}


def reference():
    """Solve analytically from the published fixture, not from observed output."""
    with localcontext() as context:
        context.prec = 60
        zero, one, half = Decimal(0), Decimal(1), Decimal("0.5")
        cap = Decimal("0.25")
        state = {branch: (zero, 50) for branch in ("open", "corrected")}
        # The synthetic reservoir stays at its equilibrium with its fixed
        # input; its storage and the explicit fluid baseline sum to 1 L.
        liquid_volume = one
        total = 100
        expected = []
        for second in range(1, 6):
            disturbance = one if second == 1 else zero
            for branch, (initial_excursion, initial_air) in state.items():
                correction = (
                    max(-cap, min(cap, half * initial_excursion))
                    if branch == "corrected" else zero
                )
                held = disturbance - correction
                # Mechanical compliance 1 L/cmH₂O, with a one-second half-life.
                excursion = half * (initial_excursion + held)
                gas_volume = one + excursion
                eq_air = Decimal(total) / (one + liquid_volume / gas_volume)
                # End volumes held for this one synthetic transfer interval.
                rate = half * (one / gas_volume + one / liquid_volume)
                # Compute the ideal final amount, then truncate the magnitude
                # of the net change. The remainder is not carried separately.
                terminal = eq_air + (Decimal(initial_air) - eq_air) * (-rate).exp()
                net_change = terminal - Decimal(initial_air)
                transfer = int(abs(net_change))
                if not transfer:
                    direction = "none"
                    air = initial_air
                elif net_change > 0:
                    direction = "fluid-to-air"
                    air = initial_air + transfer
                else:
                    direction = "air-to-fluid"
                    air = initial_air - transfer
                state[branch] = (excursion, air)
                expected.append((
                    branch, second * 1000, disturbance, held, excursion, direction,
                    transfer, air, total - air, total,
                ))
    return expected


def compare(stdout):
    lines = stdout.decode("ascii").split("\n")
    expected = reference()
    if tuple(lines[:5]) != HEAD or len(lines) != 16 or lines[-1]:
        raise ValueError("unexpected coupled-feedback schema, columns, or row count")
    largest_abs_error = Decimal(0)
    with localcontext() as context:
        context.prec = 60
        for line_num, (line, row) in enumerate(zip(lines[5:-1], expected), start=6):
            fields = line.split("\t")
            if len(fields) != len(COLUMNS):
                raise ValueError(f"line {line_num}: unexpected column count")
            for index, (field, target) in enumerate(zip(fields, row)):
                if index in DECIMAL_FIELDS:
                    if len(field) > 40 or not NUMBER.fullmatch(field):
                        raise ValueError(f"line {line_num}: invalid {COLUMNS[index]}")
                    got = Decimal(field)
                    if not got.is_finite() or not (Decimal("-1e6") <= got <= Decimal("1e6")):
                        raise ValueError(f"line {line_num}: out-of-range {COLUMNS[index]}")
                    error = abs(got - target)
                    valid = error <= max(ABS_TOL, REL_TOL * max(abs(got), abs(target)))
                    largest_abs_error = max(largest_abs_error, error)
                else:
                    valid = field == str(target)
                if not valid:
                    raise ValueError(f"line {line_num}: {COLUMNS[index]} expected {target}, found {field}")
    return {
        "schema": "simumonde-p01-coupled-feedback-verification-v1",
        "scope": "one fixed synthetic coupled fixture; not clinical validation",
        "rows_verified": len(expected),
        "comparisons": len(expected) * len(COLUMNS),
        "absolute_tolerance": str(ABS_TOL),
        "relative_tolerance": str(REL_TOL),
        "max_decimal_absolute_error": str(largest_abs_error),
        "reference": [
            dict(zip(COLUMNS, [str(value) if isinstance(value, Decimal) else value for value in row]))
            for row in expected
        ],
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path, help="trusted compiled simumonde-medical executable")
    options = parser.parse_args()
    try:
        binary = options.binary.resolve(strict=True)
        result = subprocess.run([binary, "coupled-feedback"], capture_output=True, timeout=15, check=True)
        if result.stderr:
            raise ValueError("unexpected stderr from coupled-feedback")
        report = compare(result.stdout)
    except (OSError, ValueError, ArithmeticError, subprocess.SubprocessError) as error:
        parser.exit(1, f"coupled feedback verification failed: {error}\n")
    print(json.dumps(report, indent=2, sort_keys=True, allow_nan=False))


if __name__ == "__main__":
    main()
