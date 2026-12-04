#!/usr/bin/env python3
"""Check direct BioGears outputs against its optional Rust adapter, not clinical validity."""

import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import math
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

PROFILES = (("male", "30", "1.78", "75"), ("female", "39", "1.66", "63"))
ALTERNATIVES = (("none", "0"), ("exercise", "0.15"))


def invoke(args, directory, seconds):
    child = subprocess.run(args, cwd=directory, timeout=seconds, capture_output=True)
    if child.returncode:
        raise RuntimeError(f"{Path(args[0]).name} exit {child.returncode}: "
                           + child.stderr.decode(errors="replace")[-512:])
    return [line.split("\t") for line in child.stdout.decode("ascii").splitlines()]


def native(binary, profile, action, level):
    with TemporaryDirectory() as work:
        return invoke([binary, *profile, action, level, "10"], work, 150)


def adapter(rust, binary, profile):
    with TemporaryDirectory() as work:
        rows = invoke([rust, "biogears", "compare", binary, work, *profile, "10000",
                       *(value for event in ALTERNATIVES for value in event)], work, 270)
        assert not list(Path(work).iterdir()), "working directories leaked"
        return rows


def close(a, b):
    return math.isclose(a, b, rel_tol=1e-9, abs_tol=1e-8)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("native_probe", type=Path)
    parser.add_argument("rust_probe", type=Path)
    args = parser.parse_args()
    binary, rust = [str(x.resolve(strict=True)) for x in (args.native_probe, args.rust_probe)]
    with TemporaryDirectory() as work:
        unsupported = subprocess.run(
            [rust, "biogears", binary, work, *PROFILES[0], "unavailable-action", "0", "1000"],
            cwd=work, capture_output=True, timeout=5,
        )
        assert unsupported.returncode and not unsupported.stdout and b"UnsupportedAction" in unsupported.stderr
        assert not list(Path(work).iterdir()), "unsupported action started a simulation"

    observations = []
    with ThreadPoolExecutor(max_workers=4) as pool:
        routes = [pool.submit(adapter, rust, binary, profile) for profile in PROFILES]
        native_routes = [[pool.submit(native, binary, profile, *action) for action in ALTERNATIVES]
                         for profile in PROFILES]
        for (future, direct_futures) in zip(routes, native_routes):
            values = []
            via_rust = future.result()
            assert len(via_rust) == len(ALTERNATIVES)
            for ((action, level), direct_future, actual) in zip(ALTERNATIVES, direct_futures, via_rust):
                direct = direct_future.result()
                assert len(direct) == 1 and len(direct[0]) == 9
                expected = direct[0]
                assert expected[:3] == ["biogears-candidate-v1", "8.2.0+1", "4195c28b"]
                assert len(actual) == 13 and actual[0] == action and float(actual[1]) == float(level)
                assert actual[2] == "biogears-8.2.0" and actual[9:] == ["replay-not-tested", "-", "-", "-"]
                expected_values, actual_values = [float(x) for x in expected[3:]], [float(x) for x in actual[3:9]]
                assert all(math.isfinite(x) for x in expected_values + actual_values)
                assert all(close(a, b) for a, b in zip(expected_values, actual_values))
                assert close(expected_values[3] - expected_values[0], 10.0)
                values.append(actual_values)
            assert all(close(a, b) for a, b in zip(values[0][:3], values[1][:3]))
            observations.append(values)
    assert observations[0][0] != observations[1][0], "both profiles produced identical observations"
    print(json.dumps({
        "scope": "simumonde-biogears-optional-technical-probe-v1",
        "binary_version": "8.2.0+1",
        "binary_revision": "4195c28b",
        "profiles": len(PROFILES),
        "direct_and_rust_matching_branches": len(PROFILES) * len(ALTERNATIVES),
        "exercise_observed_on_selected_outputs": [
            any(not close(a, b) for a, b in zip(control[4:], exercise[4:]))
            for control, exercise in observations
        ],
        "unsupported_refused_before_execution": True,
        "replay_tested": False,
        "clinical_validation": False,
    }, sort_keys=True))


if __name__ == "__main__":
    main()
