#!/usr/bin/env python3
"""Check the real P01 calculated CLI against a high-precision synthetic oracle."""

import argparse
from decimal import Decimal as D, localcontext
import json
from pathlib import Path
import subprocess

HEADER = [
    "schema=1",
    "fixture=calculated-scenario",
    "intended_use=fictional-simulation",
    "subject=sim-adult-demo-01",
    "event\telapsed_ms\theld_airway_cmh2o\theld_inflow_ml_per_s\t"
    "air_volume_l\tfluid_volume_l\tdelta_concentration_nmol_per_l\t"
    "transfer_direction\ttransfer_nmol\tbefore_air_nmol\tbefore_fluid_nmol\t"
    "after_air_nmol\tafter_fluid_nmol\ttotal_nmol",
]
TOL = D("1e-12")


def verify(trace):
    lines = trace.splitlines()
    if len(lines) != 8 or lines[:5] != HEADER:
        raise ValueError("unexpected calculated-scenario schema, labels or row count")
    result = []
    with localcontext() as ctx:
        # Derive mechanically held values independently from the pinned fixture
        # definition, not the volumes reported by the binary under verification.
        ctx.prec = 50
        ln2 = D(2).ln()
        air_inventory, fluid_inventory = 50, 50
        excursion, arterial_storage = D(0), D(8)
        arterial_in = 8 * ln2
        for line, elapsed, event, drive in zip(lines[5:], (1000, 2000, 3000),
                ("equal-concentration", "compressed-air-store", "expanded-air-store"),
                map(D, ("0", "-0.5", "0.5")), strict=True):
            excursion = (excursion + drive) / 2
            arterial_storage = (arterial_storage + arterial_in / ln2) / 2
            air_volume = 1 + excursion
            fluid_volume = D("0.992") + arterial_storage / 1000
            difference = air_inventory / air_volume - fluid_inventory / fluid_volume
            target_air = 100 * air_volume / (air_volume + fluid_volume)
            decay = (-(1 / air_volume + 1 / fluid_volume) / 2).exp()
            continuous = target_air + (air_inventory - target_air) * decay
            directed = continuous - air_inventory
            magnitude = int(abs(directed))
            expected_direction = "none" if not magnitude else (
                "air-to-fluid" if directed < 0 else "fluid-to-air")
            next_air = air_inventory + (-magnitude if directed < 0 else magnitude)
            next_fluid = 100 - next_air
            row = line.split("\t")
            discrete = [event, str(elapsed)]
            inventories = [expected_direction, str(magnitude), str(air_inventory),
                           str(fluid_inventory), str(next_air), str(next_fluid), "100"]
            if len(row) != 14 or row[:2] != discrete or row[7:] != inventories:
                raise ValueError(f"{event}: time, direction or exact inventory differs")
            for column, actual, expected in zip(
                    ("held pressure", "held inflow", "air volume", "fluid volume", "concentration delta"),
                    row[2:7], (drive, arterial_in, air_volume, fluid_volume, difference),
                    strict=True):
                value = D(actual)
                if not value.is_finite() or abs(value - expected) > TOL * max(1, abs(expected)):
                    raise ValueError(f"{event}: {column} differs from analytical reference")
            if not (0 <= abs(directed) - magnitude < 1 and 0 <= next_air <= 100):
                raise ValueError(f"{event}: quantization or conservation invariant failed")
            result.append({"event": event, "elapsed_ms": elapsed,
                           "continuous_air_nmol": str(continuous),
                           "quantization_nmol": str(abs(directed) - magnitude),
                           "committed_air_nmol": next_air, "committed_fluid_nmol": next_fluid})
            air_inventory, fluid_inventory = next_air, next_fluid
    return {"schema": "p01-coupled-verification-v1", "scope": "fixed synthetic calculated fixture only",
            "floating_absolute_tolerance": str(TOL), "floating_relative_tolerance": str(TOL),
            "rows": result}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    binary = parser.parse_args().binary.resolve()
    try:
        completed = subprocess.run([binary, "calculated-scenario"], capture_output=True,
                                   timeout=15, check=True, text=True, encoding="ascii")
        if completed.stderr:
            raise ValueError("unexpected diagnostic from the reference run")
        evidence = verify(completed.stdout)
    except (OSError, ValueError, ArithmeticError, subprocess.SubprocessError) as error:
        parser.exit(1, f"P01 coupled verification failed: {error}\n")
    print(json.dumps(evidence, sort_keys=True))


if __name__ == "__main__":
    main()
