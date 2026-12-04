#!/usr/bin/env python3
"""Check one synthetic conditioned comparison against two independent native runs."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import math
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

SHARED = (b"profile\tmale\t35\t1.78\t75\n"
          b"condition\tchronic-anemia\t0.15\n"
          b"control\texercise\n")
SAMPLES = b"sample\t200\nsample\t1000\nsample\t5000\nsample\t10000\n"
REFERENCE = [(0, "0"), (1000, "0.05")]
ALTERNATE = [(0, "0"), (1000, "0.18")]


def events(name, values):
    return "".join(f"{name}\t{at}\t{level}\n" for at, level in values).encode("ascii")


def require(ok, message):
    if not ok:
        raise RuntimeError(message)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for positional in ("pulse_probe", "pulse_data_root", "rust_probe"):
        parser.add_argument(positional, type=Path)
    args = parser.parse_args()
    native, data, rust = [str(x.resolve(strict=True)) for x in vars(args).values()]
    common = [rust, "request-stdin", "run", "pulse-4.4.0", native, data]

    def read(request, cwd):
        child = subprocess.run(
            common, cwd=cwd, input=request, capture_output=True, timeout=250
        )
        require(child.returncode == 0 and not child.stderr, f"process refused: {child.stderr!r}")
        return [r.split("\t") for r in child.stdout.decode("ascii").splitlines()]

    with TemporaryDirectory() as work:
        pair = (b"simumonde-synthetic-conditioned-comparison-v1\n" + SHARED
                + events("reference", REFERENCE) + events("alternate", ALTERNATE) + SAMPLES)
        prefix = b"simumonde-synthetic-conditioned-program-v1\n" + SHARED
        with ThreadPoolExecutor(max_workers=3) as pool:
            jobs = [pool.submit(read, data, work) for data in (
                pair, prefix + events("event", REFERENCE) + SAMPLES,
                prefix + events("event", ALTERNATE) + SAMPLES
            )]
            paired, reference, alternate = [job.result() for job in jobs]
        header, *rows = paired
        require(header == [
            "simumonde-comparison-v1", "pulse-4.4.0", "4.4.0", "5e29e5b",
            "1000", "5", "observed-prefix-exact"
        ], "unexpected provenance or boundary")
        require(len(rows) == len(reference) == len(alternate) == 5, "invalid row count")
        prefix_count, different = 0, 0
        for row, left, right, offset in zip(rows, reference, alternate, (0, 200, 1000, 5000, 10000)):
            require(row[:2] == ["pair", str(offset)] and len(row) == 8, "pair offset or shape")
            require(len(left) == len(right) == 10 and left[6] == right[6] == str(offset),
                    "independent record shape or offset")
            check = lambda a, b: all(
                math.isclose(float(x), float(y), rel_tol=0.0, abs_tol=0.000000002)
                for x, y in zip(a, b)
            )
            require(check(row[2:5], left[7:]) and check(row[5:8], right[7:]),
                    "one trajectory differs from independent execution")
            if offset <= 1000:
                require(row[2:5] == row[5:8], "observed prefix differs")
                prefix_count += 1
            elif row[3:5] != row[6:8]:
                different += 1
        require(different > 0, "fixture did not produce different post-boundary observations")
        refused = subprocess.run(
            [rust, "request-stdin", "run", "biogears-8.2.0", "not-a-native-probe", work],
            cwd=work, input=pair, capture_output=True, timeout=4
        )
        require(refused.returncode == 2 and not refused.stdout and
                refused.stderr == b"simumonde-request-error-v1\tunsupported-request\n",
                "unsupported provider was not refused at preflight")
        require(not list(Path(work).iterdir()), "request leaves local files behind")
    print(json.dumps({
        "scope": "simumonde-native-conditioned-comparison-v1", "fixture_rows": 5,
        "agreeing_prefix_rows": prefix_count, "different_post_boundary_rows": different,
        "matches_independent_runs": True, "unsupported_provider_refused": True,
        "clinical_validation": False, "treatment_evaluated": False,
    }, sort_keys=True))


if __name__ == "__main__":
    main()
