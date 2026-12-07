"""Private numerical witness: exercised native code, no cell or clinical model."""
import argparse
from dataclasses import dataclass
from decimal import Decimal as D, localcontext
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import sys
import tempfile

SCHEMA = "simumonde-physipkpd-biofvm-inert-v1"
REPORT = "simumonde-physipkpd-biofvm-native-v1\t1.14.2\t23e121a16d19\tno-events"
SCOPE = "scope\tone-moving-quarter\tvoxel-2\tinterval-before-move\tunitless"
COMPLETE = "complete\t9\t8\tno-cells-no-clinical-inference"
LIMIT = 16_384
CAP = D("4e-11")
WIDTH = 8


@dataclass(frozen=True)
class Plan:
    initial: int
    retention: int
    boundary: int

    def rows(self):
        return [f"initial\t{self.initial}", f"retention-ppm\t{self.retention}",
                f"handoff-tick\t{self.boundary}"]


def require(condition):
    if not condition:
        raise ValueError("unverified inert handoff")


def plan(raw):
    require(len(raw) <= 235 and raw.endswith(b"\n") and b"\r" not in raw)
    title, *rows = raw[:-1].decode("ascii").split("\n")
    require(title == SCHEMA and len(rows) == 3)
    values = []
    for row, name, lo, hi in zip(rows, ("initial", "retention-ppm", "handoff-tick"),
                                 (1, 250000, 2), (64, 999999, 6), strict=True):
        tag, sep, word = row.partition("\t")
        require(tag == name and sep and re.fullmatch(r"[1-9][0-9]{0,5}", word))
        value = int(word)
        require(lo <= value <= hi)
        values.append(value)
    return Plan(*values)


def diffuse(old):
    # Independent dense elimination of (I - dt D L) x = old,
    # including both reflecting boundaries. The native solver uses a
    # specialized one-dimensional tridiagonal factorization instead.
    a = [[D(0)] * WIDTH + [old[i]] for i in range(WIDTH)]
    coefficient = D(1) / 32
    for i, row in enumerate(a):
        row[i] = D(1)
        for neighbor in (i - 1, i + 1):
            if 0 <= neighbor < WIDTH:
                row[i] += coefficient
                row[neighbor] -= coefficient
    for col in range(WIDTH):
        divisor = a[col][col]
        a[col] = [v / divisor for v in a[col]]
        for row in range(WIDTH):
            if row != col:
                factor = a[row][col]
                a[row] = [v - factor * b for v, b in zip(a[row], a[col], strict=True)]
    return [row[-1] for row in a]


def oracle(request):
    with localcontext() as ctx:
        ctx.prec = 55
        retention = D(request.retention) / 1_000_000
        source = reference = D(request.initial)
        field = [D(0)] * WIDTH
        results = []
        for tick in range(9):
            if tick:
                source *= retention
                reference *= retention
                field = diffuse(field)
            before = source
            moved = before / 4 if tick == request.boundary else D(0)
            field[2] += moved
            source -= moved
            results.append((reference, before, source, moved, *field, *([D(0)] * WIDTH)))
        return results


def _scalar(value):
    require(len(value) <= 44 and re.fullmatch(r"[0-9]+(?:\.[0-9]+)?(?:e[+-]?[0-9]{1,3})?", value))
    result = D(value)
    require(D(0) <= result <= D(64))
    return result


def verify(request, native):
    require(0 < len(native) <= LIMIT and native.endswith(b"\n") and b"\r" not in native)
    rows = native[:-1].decode("ascii").split("\n")
    require(len(rows) == 15 and rows[:5] == [REPORT, *request.rows(), SCOPE] and rows[-1] == COMPLETE)
    maximum = D(0)
    max_mass_error = D(0)
    transferred = D(0)
    for tick, (wire, expected) in enumerate(zip(rows[5:-1], oracle(request), strict=True)):
        tokens = wire.split("\t")
        require(len(tokens) == 22 and tokens[:2] == ["sample", str(tick)])
        values = tuple(_scalar(v) for v in tokens[2:])
        _, before, after, moved, *states = values
        field, control = states[:WIDTH], states[WIDTH:]
        require(not any(control))
        if tick < request.boundary:
            require(moved == 0 and not any(field) and before == after)
        elif tick == request.boundary:
            require(moved > 0 and field[2] == moved and sum(field) == moved)
            require(abs(before - after - moved) <= CAP)
            transferred = moved
        else:
            require(moved == 0 and before == after and field[1] > 0 and field[3] > 0)
        max_mass_error = max(max_mass_error, abs(sum(field) - transferred))
        maximum = max(maximum, *(abs(a - b) for a, b in zip(values, expected, strict=True)))
    require(maximum <= CAP and max_mass_error <= CAP)
    return {"schema": "simumonde-inert-physipkpd-handoff-proof-v1",
            "checked_values": 180, "one_handoff": True, "zero_control": True,
            "maximum_absolute_numerical_error": str(maximum), "maximum_field_mass_error": str(max_mass_error),
            "native_trace_sha256": hashlib.sha256(native).hexdigest(),
            "scheduled_events": 0, "cells": 0, "clinical_validation": False,
            "third_party_assets_distributed": False, "release_authorized": False}


def run(binary, pin, raw, *, trace_wire=False):
    request = plan(raw)
    require(re.fullmatch(r"[0-9a-f]{64}", pin) and sys.platform == "linux")
    m = binary.lstat()
    require(stat.S_ISREG(m.st_mode) and 0 < m.st_size < 8 * 1024 * 1024)
    fd = os.open(binary, os.O_RDONLY | os.O_NOFOLLOW)
    with os.fdopen(fd, "rb") as source:
        instance = os.fstat(source.fileno())
        require((instance.st_dev, instance.st_ino, instance.st_size) == (m.st_dev,m.st_ino,m.st_size))
        program = source.read(m.st_size + 1)
    require(len(program) == m.st_size and hashlib.sha256(program).hexdigest() == pin)
    prlimit = shutil.which("prlimit", path=os.defpath)
    require(prlimit)
    with tempfile.TemporaryDirectory(prefix="simumonde-inert-physipkpd-") as tmp:
        base = Path(tmp)
        local = base / "probe"
        local.write_bytes(program)
        local.chmod(0o500)
        proofs = []
        reference_trace = None
        for name in ("left", "right"):
            work = base / name
            work.mkdir(mode=0o700)
            with (work / "out").open("xb") as out, (work / "err").open("xb") as err:
                done = subprocess.run([prlimit, "--cpu=8", f"--fsize={LIMIT}", "--", local],
                                      input=raw, stdout=out, stderr=err, cwd=work, timeout=12,
                                      env={"LC_ALL":"C","PATH":"/no-programs-allowed","OMP_NUM_THREADS":"1"},
                                      check=False)
            require(done.returncode == 0 and (work / "err").stat().st_size == 0)
            native = (work / "out").read_bytes()
            proofs.append(verify(request, native))
            if reference_trace is None:
                reference_trace = native
            else:
                require(reference_trace == native)
        require(proofs[0] == proofs[1])
        if trace_wire:
            return reference_trace
        return {**proofs[0], "separate_runs_byte_identical": True, "binary_sha256": pin}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--binary-sha256", required=True)
    parser.add_argument("--trace-wire", action="store_true")
    args = parser.parse_args()
    try:
        report = run(args.binary, args.binary_sha256, sys.stdin.buffer.read(236),
                     trace_wire=args.trace_wire)
        # Print only after both native runs and the oracle.
        if args.trace_wire:
            sys.stdout.buffer.write(report)
        else:
            print(json.dumps(report, sort_keys=True))
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        parser.exit(2, "physipkpd-inert-handoff-refused\n")


if __name__ == "__main__":
    main()
