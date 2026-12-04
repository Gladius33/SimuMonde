#!/usr/bin/env python3
"""Compare caller-stream and file execution with the configured native engines."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

PROFILE = b"profile\tmale\t35\t1.78\t75\n"
BASIC = (
    b"simumonde-synthetic-scenario-v1\n" + PROFILE +
    b"request\texercise\t0.15\t10000\n"
)
CONDITION = (
    b"simumonde-synthetic-condition-scenario-v1\n" + PROFILE +
    b"condition\tchronic-anemia\t0.15\nbaseline\t10000\n"
)
CONDITIONED = (
    b"simumonde-synthetic-conditioned-program-v1\n" + PROFILE +
    b"condition\tchronic-anemia\t0.15\ncontrol\texercise\nevent\t0\t0.15\n"
    b"event\t5000\t0\nsample\t200\nsample\t1000\nsample\t10000\n"
)


def require(value, message):
    if not value:
        raise RuntimeError(message)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for positional in ("pulse_probe", "pulse_data_root", "biogears_probe", "rust_probe"):
        parser.add_argument(positional, type=Path)
    args = parser.parse_args()
    pulse, data, bio, rust = [str(x.resolve(strict=True)) for x in vars(args).values()]

    def run(argv, cwd, payload=None):
        return subprocess.run(
            [rust, *argv], cwd=cwd, input=payload, capture_output=True, timeout=140
        )

    def compare(is_bio, suffix, payload, expected_rows):
        provider = "biogears-8.2.0" if is_bio else "pulse-4.4.0"
        with TemporaryDirectory() as work:
            path = Path(work, "scenario.tsv")
            path.write_bytes(payload)
            cfg = [bio, work] if is_bio else [pulse, data]
            actual = run(["request-stdin", "run", provider, *cfg], work, payload)
            prefix = ["biogears"] if is_bio else []
            expected = run([*prefix, f"run-{suffix}", *cfg, str(path)], work)
            case = f"{provider}/{suffix}"
            require(actual.returncode == expected.returncode == 0, f"{case}: execution refused")
            require(actual.stdout == expected.stdout, f"{case}: file and stream output differ")
            require(len(actual.stdout.splitlines()) == expected_rows, f"{case}: wrong row count")
            require(path.read_bytes() == payload, f"{case}: modified input file")
            return [provider, suffix, expected_rows]

    cases = [
        (False, "scenario", BASIC, 1),
        (True, "scenario", BASIC, 1),
        (False, "condition-scenario", CONDITION, 1),
        (True, "condition-scenario", CONDITION, 1),
        (False, "conditioned-scenario", CONDITIONED, 4),
    ]
    with ThreadPoolExecutor(max_workers=4) as pool:
        rows = [f.result() for f in [pool.submit(compare, *case) for case in cases]]

    with TemporaryDirectory() as work:
        denied = run(
            ["request-stdin", "run", "biogears-8.2.0", "never-an-executable", work],
            work, CONDITIONED
        )
        require(
            denied.returncode == 2 and not denied.stdout and
            denied.stderr == b"simumonde-request-error-v1\tunsupported-request\n" and
            not list(Path(work).iterdir()),
            "incompatible composition was not refused at the contract boundary",
        )
    print(json.dumps({
        "scope": "local-p01-stdio-v1",
        "native_execution_vs_file_exact": rows,
        "unsupported_before_native_execution": True,
        "clinical_validation": False,
        "treatment_evaluated": False,
    }, sort_keys=True))


if __name__ == "__main__":
    main()
