#!/usr/bin/env python3
"""Check causal trigger and restart behavior of a trusted installed P01 CLI."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

PROGRAM_HEADER = b"p01-boundary-program-v1\nduration_ms\tairway_cmh2o\tinflow_ml_per_s\n"
PROGRAM = PROGRAM_HEADER + (
    b"1000\t0\t5.545177444479562\n1000\t-0.5\t5.545177444479562\n"
    b"1000\t0.5\t5.545177444479562\n1000\t0.25\t5.545177444479562\n"
)
FINAL_CROSSING_PROGRAM = PROGRAM_HEADER + (
    b"1000\t0\t5.545177444479562\n1000\t0\t5.545177444479562\n"
    b"1000\t0.5\t5.545177444479562\n"
)
BYTE_ALTERED_PROGRAM = PROGRAM.replace(b"1000\t0\t", b"1000\t0.0\t", 1)
TRACE_HEADER = (
    b"schema=1\nfixture=authored-boundary\nintended_use=fictional-simulation\n"
    b"subject=sim-adult-demo-01\n"
    b"index\tstep_ms\telapsed_ms\theld_airway_cmh2o\theld_inflow_ml_per_s\t"
    b"air_excursion_l\tair_pressure_cmh2o\tfinal_air_flow_l_per_s\t"
    b"fluid_excess_ml\tfluid_outflow_ml_per_s\ttransfer_direction\ttransfer_nmol\t"
    b"air_nmol\tfluid_nmol\ttotal_nmol\n"
)
SUMMARY_HEADER = (
    b"schema=1\nfixture=authored-trigger\nintended_use=fictional-simulation\n"
    b"threshold_cmh2o=0.1\n"
)
THRESHOLD = "0.1"
ALTERNATE_THRESHOLD = "0.125"
TIMEOUT_SECONDS = 15
MAX_CHECKPOINT_BYTES = 34 * 1024


def binary_hash(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(128 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def run(binary, directory, *arguments, source=PROGRAM, reject=False):
    result = subprocess.run(
        [binary, *arguments], input=source, cwd=directory,
        capture_output=True, timeout=TIMEOUT_SECONDS,
    )
    if reject:
        if result.returncode <= 0 or result.stdout or not result.stderr:
            raise ValueError(f"{arguments[0]} did not reject without stdout")
        return b""
    if result.returncode or result.stderr:
        raise ValueError(f"{arguments[0]} did not complete cleanly (exit {result.returncode})")
    return result.stdout


def checkpoint_bytes(path):
    if not path.is_file() or path.is_symlink():
        raise ValueError("checkpoint is not a regular file")
    with path.open("rb") as stream:
        data = stream.read(MAX_CHECKPOINT_BYTES + 1)
    if not 0 < len(data) <= MAX_CHECKPOINT_BYTES:
        raise ValueError("checkpoint is outside its size bound")
    return data


def trace_rows(output, count):
    if not output.startswith(TRACE_HEADER):
        raise ValueError("unexpected authored trace schema")
    pieces = output[len(TRACE_HEADER):].splitlines(keepends=True)
    if len(pieces) != count or not all(row.endswith(b"\n") for row in pieces):
        raise ValueError("unexpected authored trace rows")
    return pieces


def commands(rows):
    selected = []
    for index, row in enumerate(rows):
        fields = row.removesuffix(b"\n").split(b"\t")
        first = [str(index).encode(), b"1000", str((index + 1) * 1000).encode()]
        if len(fields) != 15 or fields[:3] != first or fields[14] != b"100":
            raise ValueError("unexpected index, elapsed time, columns or inventory total")
        selected.append(fields[3].decode("ascii"))
    return selected


def verify(binary):
    if not binary.is_file() or not os.access(binary, os.X_OK):
        raise ValueError("binary must be a regular executable")
    sha256 = binary_hash(binary)
    with tempfile.TemporaryDirectory(prefix="simumonde installed trigger ") as temp:
        directory = Path(temp)
        summary = run(binary, directory, "authored-trigger", THRESHOLD)
        if summary != SUMMARY_HEADER + (
            b"trigger=selected\nsource_ms=2000\nobserved_cmh2o=-0.25\n"
            b"selected_next_index=2\ncommand_changed=true\nfirst_divergence_index=2\n"
        ):
            raise ValueError("unexpected causal event summary")
        original = run(binary, directory, "authored-run")
        whole = run(binary, directory, "authored-trigger-run", THRESHOLD)
        whole_rows = trace_rows(whole, 4)
        baseline_commands = commands(trace_rows(original, 4))
        effective_commands = commands(whole_rows)
        if baseline_commands != ["0", "-0.5", "0.5", "0.25"]:
            raise ValueError("unexpected baseline command sequence")
        if effective_commands != ["0", "-0.5", "0", "0.25"]:
            raise ValueError("the trigger did not preserve the later authored command")
        other = run(binary, directory, "authored-trigger-run", ALTERNATE_THRESHOLD)
        identical_source = run(binary, directory, "authored-trigger-run", THRESHOLD, source=BYTE_ALTERED_PROGRAM)
        if other != whole or identical_source != whole:
            raise ValueError("negative tests must use an identical effective trace")

        passed_splits = []
        for split in (1, 3):
            checkpoint = directory / f"split {split}.bin"
            prefix = run(binary, directory, "authored-trigger-save", THRESHOLD, str(split), checkpoint)
            before = checkpoint_bytes(checkpoint)
            suffix = run(binary, directory, "authored-trigger-resume", THRESHOLD, checkpoint)
            if prefix != TRACE_HEADER + b"".join(whole_rows[:split]):
                raise ValueError(f"saved prefix {split} differs from uninterrupted execution")
            suffix_rows = trace_rows(suffix, 4 - split)
            if prefix + b"".join(suffix_rows) != whole:
                raise ValueError(f"resumed split {split} differs from uninterrupted execution")
            run(binary, directory, "authored-trigger-save", THRESHOLD, str(split), checkpoint, reject=True)
            run(binary, directory, "authored-trigger-resume", ALTERNATE_THRESHOLD, checkpoint, reject=True)
            run(binary, directory, "authored-trigger-resume", THRESHOLD, checkpoint, source=BYTE_ALTERED_PROGRAM, reject=True)
            if checkpoint_bytes(checkpoint) != before:
                raise ValueError("a restart or refusal changed checkpoint bytes")
            passed_splits.append(split)

        final_summary = run(binary, directory, "authored-trigger", THRESHOLD, source=FINAL_CROSSING_PROGRAM)
        final_baseline = run(binary, directory, "authored-run", source=FINAL_CROSSING_PROGRAM)
        final_effective = run(binary, directory, "authored-trigger-run", THRESHOLD, source=FINAL_CROSSING_PROGRAM)
        final_rows = trace_rows(final_baseline, 3)
        final_pressure = [float(row.split(b"\t")[6]) for row in final_rows]
        if final_pressure != [0.0, 0.0, 0.25]:
            raise ValueError("the no-event program did not cross only at the last frontier")
        if final_summary != SUMMARY_HEADER + b"trigger=none\n" or final_baseline != final_effective:
            raise ValueError("a crossing at the last frontier must not cause an event")

    if binary_hash(binary) != sha256:
        raise ValueError("binary changed during verification")
    return {
        "schema": "simumonde-p01-installed-trigger-verification-v1",
        "status": "verified",
        "binary_sha256": sha256,
        "program_sha256": hashlib.sha256(PROGRAM).hexdigest(),
        "trace_sha256": hashlib.sha256(whole).hexdigest(),
        "passed_split_rows": passed_splits,
        "source_ms": 2000,
        "selected_next_index": 2,
        "effective_airway_commands_cmh2o": effective_commands,
        "final_crossing": "no-event",
        "scope": "fixed synthetic installed-CLI case; no clinical validation",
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
        parser.exit(1, f"installed trigger verification failed: {error}\n")
    print(json.dumps(evidence, sort_keys=True, separators=(",", ":"), allow_nan=False))


if __name__ == "__main__":
    main()
