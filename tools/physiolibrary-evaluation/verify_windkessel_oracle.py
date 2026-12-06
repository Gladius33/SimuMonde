#!/usr/bin/env python3
"""Check direct and FMI wires independently against the fixed hydraulic closed form."""
import argparse
from hashlib import sha256
import json
import math
from pathlib import Path
import re
import stat

from windkessel_oracle import SAMPLE_COUNT, observation_grid

SCHEMA = "simumonde-windkessel-fixed-oracle-check-v1"
DIGEST = re.compile(r"[0-9a-f]{64}")
NUMBER = re.compile(rb"(?:0|[1-9][0-9]*)(?:\.[0-9]+)?(?:[eE][+-]?[0-9]{1,3})?")
MODES = {"known-phase": 5034, "uniform-fine": 1_000_000}
LABELS = ("gauge_pressure_Pa", "outlet_flow_m3_s", "inlet_absolute_Pa", "outlet_absolute_Pa")
UNITS = b"units\telapsed-ms\tPa\tm3/s\tPa\tPa"
SCOPE = "fixed-educational-component-only"
END = b"complete\t251\tno-patient-treatment-or-outcomes"
MAX = 64 * 1024
DIRECT_LIMITS = (1e-4, 1e-12, 1e-4, 1e-8)
FMI_LIMITS = (1.0, 1e-8, 1.0, 1e-8)


def require(ok, message):
    if not ok:
        raise ValueError(message)


def read(path):
    details = path.lstat()
    require(stat.S_ISREG(details.st_mode) and 0 < details.st_size <= MAX,
            "expected one bounded local regular wire")
    with path.open("rb") as file:
        raw = file.read(MAX + 1)
    require(0 < len(raw) <= MAX, "invalid fixed reference wire size")
    return raw


def check_wire(wire, expected, headers):
    require(type(wire) is bytes and 0 < len(wire) <= MAX and wire.isascii()
            and sha256(wire).hexdigest() == expected, "unapproved fixed reference wire bytes")
    lines = wire.split(b"\n")
    n = len(headers)
    require(len(lines) == SAMPLE_COUNT + n + 2 and lines[:n] == headers and lines[-2:] == [END, b""],
            "unexpected wire artifact, fixed grid, scope or setting")
    samples = []
    for i, line in enumerate(lines[n:-2]):
        cols = line.split(b"\t")
        require(len(cols) == 6 and cols[:2] == [b"sample", str(i * 20).encode("ascii")],
                "noncanonical or incomplete observation grid")
        require(all(0 < len(value) <= 64 and NUMBER.fullmatch(value) for value in cols[2:]),
                "noncanonical hydraulic value")
        values = tuple(map(float, cols[2:]))
        require(all(math.isfinite(x) and 0 <= x < 1e8 for x in values), "invalid hydraulic value")
        samples.append(values)
    return samples


def measure(samples, grid, limits):
    max_error = [0.] * len(LABELS)
    at = [0] * len(LABELS)
    for values, (time_ms, *reference) in zip(samples, grid, strict=True):
        for i, (actual, predicted) in enumerate(zip(values, reference, strict=True)):
            error = abs(actual - predicted)
            if error > max_error[i]:
                max_error[i], at[i] = error, time_ms
    return {key: {"maximum_delta": v, "limit": limit, "at_elapsed_ms": t, "passes": v <= limit}
            for key, v, t, limit in zip(LABELS, max_error, at, limits, strict=True)}


def verify(direct, fmi, direct_sha, fmi_sha, fmu_sha, direct_manifest, mode):
    require(all(type(s) is str and DIGEST.fullmatch(s) for s in (direct_sha, fmi_sha, fmu_sha, direct_manifest))
            and mode in MODES, "expected full approved digest values and one measured setting")
    d = check_wire(direct, direct_sha, [
        f"simumonde-windkessel-direct-wire-v1\t{direct_manifest}\t{fmu_sha}\t{SCOPE}".encode("ascii"), UNITS])
    q = check_wire(fmi, fmi_sha, [
        f"simumonde-windkessel-native-wire-v1\tPhysiolibrary-3.0.0\t{fmu_sha}\t{SCOPE}".encode("ascii"),
        f"setting\t{mode}\t{MODES[mode]}".encode("ascii"), UNITS])
    grid = observation_grid()
    d_metrics, q_metrics = measure(d, grid, DIRECT_LIMITS), measure(q, grid, FMI_LIMITS)
    result = {"schema": SCHEMA, "scope": SCOPE, "fmu_sha256": fmu_sha, "mode": mode,
              "direct_manifest_sha256": direct_manifest, "direct_wire_sha256": direct_sha,
              "fmi_wire_sha256": fmi_sha, "observations_per_wire": SAMPLE_COUNT, "observables_per_wire": len(LABELS),
              "direct": d_metrics, "fmi": q_metrics, "runtime_executed": False, "clinical_validation": False,
              "does_not_check_inertial_branch": True, "fit_to_simulator_output": False}
    accepted = all(m["passes"] for output in (d_metrics, q_metrics) for m in output.values())
    return result | {"accepted": accepted}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--direct", type=Path, required=True)
    parser.add_argument("--fmi", type=Path, required=True)
    parser.add_argument("--direct-wire-sha256", required=True)
    parser.add_argument("--fmi-wire-sha256", required=True)
    parser.add_argument("--fmu-sha256", required=True)
    parser.add_argument("--direct-manifest-sha256", required=True)
    parser.add_argument("--mode", choices=MODES, required=True)
    a = parser.parse_args()
    try:
        result = verify(read(a.direct), read(a.fmi), a.direct_wire_sha256, a.fmi_wire_sha256,
                        a.fmu_sha256, a.direct_manifest_sha256, a.mode)
    except (OSError, ValueError, TypeError) as error:
        parser.exit(2, f"fixed hydraulic oracle refused: {error}\n")
    print(json.dumps(result, sort_keys=True, allow_nan=False))
    return 0 if result["accepted"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
