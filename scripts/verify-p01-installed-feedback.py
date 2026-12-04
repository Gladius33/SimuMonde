#!/usr/bin/env python3
"""Qualify two fixed fictional feedback fixtures of a trust-verified binary.

This is not installer, signature validation, medical validation or release.
The binary must already be trusted by the operator. This script explicitly
uses its checked-in sibling coupled-feedback oracle as another trusted tool.
"""

import argparse
from decimal import Decimal
import hashlib
import json
from pathlib import Path
import re
import stat
import subprocess
import sys
import tempfile

BINARY_LIMIT = 64 * 1024 * 1024
TRACE_LIMIT = 32 * 1024
TOLERANCE = Decimal("1e-12")
NUMBER = re.compile(r"-?(?:0|[1-9][0-9]*)(?:\.[0-9]+)?(?:[eE][+-]?[0-9]+)?\Z")
COLUMNS = (
    "elapsed_ms", "disturbance_cmh2o", "open_command_cmh2o",
    "corrected_command_cmh2o", "open_excursion_l", "corrected_excursion_l",
)
HEAD = ("schema=1", "fixture=synthetic-feedback", "intended_use=fictional-simulation", "release_ms=1000")


def require(ok, message):
    if not ok:
        raise ValueError(message)


def executable_digest(binary):
    mode = binary.stat()
    require(stat.S_ISREG(mode.st_mode) and 0 < mode.st_size <= BINARY_LIMIT,
            "trusted executable must be a bounded regular file")
    digest = hashlib.sha256()
    remaining = mode.st_size
    with binary.open("rb") as source:
        while remaining:
            block = source.read(min(remaining, 256 * 1024))
            require(bool(block), "trusted executable changed during hashing")
            digest.update(block)
            remaining -= len(block)
        require(not source.read(1), "trusted executable changed during hashing")
    return digest.hexdigest()


def number(field):
    require(len(field) <= 40 and NUMBER.fullmatch(field), "invalid synthetic numeric field")
    value = Decimal(field)
    require(value.is_finite() and abs(value) <= Decimal("1e6"), "out-of-range synthetic numeric field")
    return value


def close(got, expected, message):
    require(abs(got - expected) <= TOLERANCE, message)


def synthetic(stdout):
    lines = stdout.decode("ascii").split("\n")
    require(len(lines) == 15 and not lines[-1] and tuple(lines[:4]) == HEAD
            and lines[8] == "\t".join(COLUMNS), "unexpected synthetic feedback schema or rows")
    half = Decimal("0.5")
    quarter = Decimal("0.25")
    cap = quarter
    # Analytic half-life equations: open x_k = 1/2 * (1/2)^k, feedback
    # x_k = 1/2 * (1/4)^k. At the first recovery step correction reaches
    # exactly the configured limit; later it is strictly inside the cap.
    open_trace = [half * half ** k for k in range(5)]
    corrected_trace = [half * quarter ** k for k in range(5)]
    for k, text in enumerate(lines[9:-1]):
        fields = text.split("\t")
        require(len(fields) == len(COLUMNS) and fields[0] == str(1000 * (k + 1)),
                "invalid synthetic time grid or row width")
        fields = [number(field) for field in fields[1:]]
        disturbance = Decimal(1 if k == 0 else 0)
        expected_correction = Decimal(0) if k == 0 else corrected_trace[k - 1] / 2
        close(fields[0], disturbance, "wrong held disturbance")
        close(fields[1], disturbance, "open command did not equal disturbance")
        close(fields[2], disturbance - expected_correction, "wrong causal feedback command")
        require(abs(fields[2] - fields[0]) <= cap + TOLERANCE, "synthetic correction exceeded its cap")
        close(fields[3], open_trace[k], "wrong open-loop excursion")
        close(fields[4], corrected_trace[k], "wrong feedback excursion")

    def trapezoids(trace):
        # Endpoints contribute half weight, all samples one second apart.
        return (trace[0] + trace[-1]) / 2 + sum(trace[1:-1])

    expected = {
        "open_peak_l": max(open_trace),
        "corrected_peak_l": max(corrected_trace),
        "open_area_l_s": trapezoids(open_trace),
        "corrected_area_l_s": trapezoids(corrected_trace),
    }
    for line, (label, target) in zip(lines[4:8], expected.items()):
        key, separator, literal = line.partition("=")
        require(bool(separator) and key == label, "unexpected synthetic metric field")
        close(number(literal), target, f"wrong closed-form {label}")
    return {"rows_verified": len(open_trace), "release_ms": 1000, "max_correction_cmh2o": str(cap),
            **{name: str(value.normalize()) for name, value in expected.items()}}


def invoke(argv, work):
    proc = subprocess.run(argv, cwd=work, capture_output=True, timeout=30, check=False)
    require(len(proc.stdout) <= TRACE_LIMIT and len(proc.stderr) <= TRACE_LIMIT,
            "unexpectedly large output from trusted executable or oracle")
    return proc


def qualify(binary):
    binary = binary.resolve(strict=True)
    oracle = Path(__file__).with_name("verify-p01-coupled-feedback.py").resolve(strict=True)
    before = executable_digest(binary)
    with tempfile.TemporaryDirectory(prefix="simumonde-installed-feedback-") as directory:
        work = Path(directory)
        result = invoke([binary, "synthetic-feedback"], work)
        require(result.returncode == 0 and not result.stderr,
                "synthetic-feedback did not execute successfully")
        synthetic_result = synthetic(result.stdout)

        # The sibling oracle invokes coupled-feedback itself using this fresh
        # cwd inherited from Python, independently of the source tree.
        result = invoke([sys.executable, oracle, "--binary", binary], work)
        require(result.returncode == 0 and not result.stderr,
                "coupled-feedback did not pass its Decimal oracle")
        coupled = json.loads(result.stdout)
        require(isinstance(coupled, dict)
                and coupled.get("schema") == "simumonde-p01-coupled-feedback-verification-v1"
                and coupled.get("rows_verified") == 10 and coupled.get("comparisons") == 100,
                "unexpected coupled-feedback verification record")

        for fixture in ("synthetic-feedback", "coupled-feedback"):
            rejected = invoke([binary, fixture, "unexpected"], work)
            require(rejected.returncode == 2 and not rejected.stdout and bool(rejected.stderr),
                    f"{fixture} did not reject extra input as a fixed scenario")
        require(not any(work.iterdir()), "a fixed feedback fixture created files")
    require(executable_digest(binary) == before, "the trusted executable changed during qualification")
    return {
        "schema": "simumonde-p01-installed-feedback-verification-v1",
        "scope": "two fixed fictional runtime fixtures; not clinical validation",
        "verified": True,
        "binary_sha256": before,
        "synthetic": synthetic_result,
        "coupled": {key: coupled[key] for key in ("rows_verified", "comparisons", "max_decimal_absolute_error")},
        "extra_arguments_rejected": ["synthetic-feedback", "coupled-feedback"],
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path, help="already trust-verified installed CLI")
    args = parser.parse_args()
    try:
        report = qualify(args.binary)
    except (OSError, ValueError, ArithmeticError, subprocess.SubprocessError) as error:
        parser.exit(1, f"installed feedback verification failed: {error}\n")
    print(json.dumps(report, sort_keys=True, allow_nan=False))


if __name__ == "__main__":
    main()
