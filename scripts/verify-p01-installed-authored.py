#!/usr/bin/env python3
"""Verify authored restart and causal output of a trusted installed P01 CLI."""

import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import subprocess
import tempfile

PROGRAM = (
    b"p01-boundary-program-v1\nduration_ms\tairway_cmh2o\tinflow_ml_per_s\n"
    b"1000\t0\t5.545177444479562\n1000\t-0.5\t5.545177444479562\n"
    b"1000\t0.5\t5.545177444479562\n1000\t0\t5.545177444479562\n"
)
ALTERED_PROGRAM = PROGRAM.replace(b"1000\t0\t", b"1000\t0.0\t", 1)
TRACE_HEADER = (
    b"schema=1\nfixture=authored-boundary\nintended_use=fictional-simulation\n"
    b"subject=sim-adult-demo-01\n"
    b"index\tstep_ms\telapsed_ms\theld_airway_cmh2o\theld_inflow_ml_per_s\t"
    b"air_excursion_l\tair_pressure_cmh2o\tfinal_air_flow_l_per_s\t"
    b"fluid_excess_ml\tfluid_outflow_ml_per_s\ttransfer_direction\ttransfer_nmol\t"
    b"air_nmol\tfluid_nmol\ttotal_nmol\n"
)
CAUSAL_FIELDS = [
    (500, None, None),
    (1000, 1000, 0.0),
    (1500, 1000, 0.0),
    (2000, 2000, -0.25),
    (2500, 2000, -0.25),
    (3000, 3000, 0.125),
    (3500, 3000, 0.125),
    (4000, 4000, 0.0625),
]
MAX_CHECKPOINT_BYTES = 33 * 1024
TIMEOUT = 15


def file_hash(path):
    digest = hashlib.sha256()
    with path.open("rb") as file:
        for chunk in iter(lambda: file.read(128 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def run(binary, directory, *arguments, source=PROGRAM, reject=False):
    result = subprocess.run(
        [binary, *arguments], input=source, cwd=directory,
        capture_output=True, timeout=TIMEOUT,
    )
    if reject:
        if result.returncode <= 0 or result.stdout or not result.stderr:
            raise ValueError(f"{arguments[0]} did not reject without stdout")
        return b""
    if result.returncode != 0 or result.stderr:
        raise ValueError(f"{arguments[0]} did not complete cleanly (exit {result.returncode})")
    return result.stdout


def rows(output, header, count):
    if not output.startswith(header) or not output.endswith(b"\n"):
        raise ValueError("unexpected record schema or missing newline")
    data = output[len(header):].splitlines(keepends=True)
    if len(data) != count:
        raise ValueError("unexpected record row count")
    return data


def checkpoint_bytes(path):
    if not path.is_file() or path.is_symlink():
        raise ValueError("checkpoint is not a regular file")
    with path.open("rb") as stream:
        data = stream.read(MAX_CHECKPOINT_BYTES + 1)
    if not 0 < len(data) <= MAX_CHECKPOINT_BYTES:
        raise ValueError("checkpoint is outside its size bound")
    return data


def observe(binary, directory, channel, unit, unavailable):
    header = (
        "schema=1\nfixture=authored-observation\nintended_use=fictional-simulation\n"
        f"period_ms=500\nchannel={channel}\nunit={unit}\n"
        "sampled_ms\tsource_ms\tstatus\tvalue\n"
    ).encode("ascii")
    output = run(binary, directory, "authored-observe", "500", channel)
    data = rows(output, header, len(CAUSAL_FIELDS))
    checked = []
    for line, (sample, source, value) in zip(data, CAUSAL_FIELDS):
        fields = line.removesuffix(b"\n").decode("ascii").split("\t")
        expected = (
            str(sample), "" if source is None else str(source),
            "no-source" if source is None else "unavailable" if unavailable else "available",
        )
        if len(fields) != 4 or tuple(fields[:3]) != expected:
            raise ValueError(f"{channel}: wrong source frontier or availability at {sample} ms")
        actual = None
        if source is not None and not unavailable:
            actual = float(fields[3])
            if not math.isclose(actual, value, rel_tol=1e-12, abs_tol=1e-12):
                raise ValueError(f"{channel}: wrong value at {sample} ms")
        elif fields[3] != "":
            raise ValueError(f"{channel}: a missing reading exposed a value")
        checked.append([sample, source, fields[2], actual])
    return checked


def verify(binary):
    if not binary.is_file() or not os.access(binary, os.X_OK):
        raise ValueError("binary must be a regular executable")
    executable_sha256 = file_hash(binary)
    with tempfile.TemporaryDirectory(prefix="simumonde installed authored ") as temp:
        directory = Path(temp)
        full = run(binary, directory, "authored-run")
        whole = rows(full, TRACE_HEADER, 4)
        for index, row in enumerate(whole):
            fields = row.removesuffix(b"\n").split(b"\t")
            time = (index + 1) * 1000
            expected = [str(index).encode(), b"1000", str(time).encode()]
            if len(fields) != 15 or fields[:3] != expected or fields[-1] != b"100":
                raise ValueError("unexpected index, elapsed time, columns or inventory total")
        splits = []
        for split in (1, 3):
            checkpoint = directory / f"split {split}.bin"
            prefix = run(binary, directory, "authored-save", str(split), checkpoint)
            before = checkpoint_bytes(checkpoint)
            suffix = run(binary, directory, "authored-resume", checkpoint)
            if prefix != TRACE_HEADER + b"".join(whole[:split]):
                raise ValueError(f"saved prefix {split} differs from uninterrupted execution")
            suffix_rows = rows(suffix, TRACE_HEADER, 4 - split)
            if prefix + b"".join(suffix_rows) != full:
                raise ValueError(f"resumed split {split} differs from uninterrupted execution")
            run(binary, directory, "authored-save", str(split), checkpoint, reject=True)
            run(binary, directory, "authored-resume", checkpoint, source=ALTERED_PROGRAM, reject=True)

            damaged = directory / f"altered {split}.bin"
            damaged_bytes = before + b"\0"
            damaged.write_bytes(damaged_bytes)
            run(binary, directory, "authored-resume", damaged, reject=True)
            if checkpoint_bytes(checkpoint) != before or checkpoint_bytes(damaged) != damaged_bytes:
                raise ValueError("an attempted continuation changed checkpoint bytes")
            splits.append(split)
        pressure = observe(binary, directory, "air-alveolar-pressure", "cmH2O", unavailable=False)
        oxygen = observe(binary, directory, "oxygen-saturation", "%", unavailable=True)

    if file_hash(binary) != executable_sha256:
        raise ValueError("binary changed during verification")
    return {
        "schema": "simumonde-p01-installed-authored-verification-v1",
        "scope": "fixed synthetic installed-CLI case; no clinical validation",
        "status": "verified",
        "binary_sha256": executable_sha256,
        "program_sha256": hashlib.sha256(PROGRAM).hexdigest(),
        "trace_sha256": hashlib.sha256(full).hexdigest(),
        "trace_rows": len(whole),
        "passed_split_rows": splits,
        "causal_columns": ["sampled_ms", "source_ms", "status", "value"],
        "air_alveolar_pressure_cmh2o": pressure,
        "oxygen_saturation": oxygen,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__, epilog=(
        "Trust the executable before use. This only tests local synthetic behavior."
    ))
    parser.add_argument("--binary", required=True, type=Path, help="already trusted installed simumonde-medical executable")
    options = parser.parse_args()
    try:
        evidence = verify(options.binary.resolve(strict=True))
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        parser.exit(1, f"installed authored verification failed: {error}\n")
    print(json.dumps(evidence, sort_keys=True, separators=(",", ":"), allow_nan=False))


if __name__ == "__main__":
    main()
