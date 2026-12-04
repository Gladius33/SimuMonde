#!/usr/bin/env python3
"""Exercise synthetic start and stop boundaries against a live pinned Pulse."""

import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import subprocess

from verify import close, output, verify_data

PROFILE = ("female", "39", "1.66", "63")
GRID = ("200", "1000", "2000", "4000", "5000", "7000", "10000")
STOP = ("0:0", "1000:0.15", "5000:0")


def matching(a, b):
    return len(a) == len(b) and all(
        x[0] == y[0] and all(close(float(i), float(j)) for i, j in zip(x[1:], y[1:]))
        for x, y in zip(a, b)
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("native_probe", type=Path)
    parser.add_argument("rust_probe", type=Path)
    parser.add_argument("data_root", type=Path)
    args = parser.parse_args()
    native, rust, data = [x.resolve(strict=True) for x in (args.native_probe, args.rust_probe, args.data_root)]
    pin = verify_data(data)

    def call_native(plan):
        header, *rows = output([str(native), str(data), *PROFILE, "exercise", "0", "program", *plan,
                                "--", *GRID], data, 150)
        assert header == ["pulse-program-v1", "4.4.0", "5e29e5b", "8"], header
        assert len(rows) == 8 and all(len(row) == 4 for row in rows)
        return rows

    def call_rust(plan):
        rows = output([str(rust), "program", str(native), str(data), *PROFILE, "exercise",
                       *plan, "--", *GRID], data, 150)
        assert len(rows) == 8 and all(len(row) == 5 and row[0] == "pulse-4.4.0" for row in rows)
        return [row[1:] for row in rows]

    with ThreadPoolExecutor(max_workers=4) as pool:
        tasks = [pool.submit(call, plan) for call, plan in [
            (call_native, STOP), (call_rust, STOP), (call_native, STOP[:2]), (call_native, STOP[:1]),
        ]]
        stopped, wrapped, held, unstimulated = [job.result() for job in tasks]
    assert [row[0] for row in stopped] == ["0", *GRID]
    assert matching(stopped, wrapped)
    assert matching(stopped[:3], unstimulated[:3]), "change applied before its boundary"
    assert not matching(stopped[3:6], unstimulated[3:6]), "exercise did not become observable"
    assert matching(stopped[:6], held[:6]), "stop applied before its boundary"
    assert not matching(stopped[6:], held[6:]), "removing exercise remained indistinguishable from holding it"
    bad = ("0:0", "2000:0.15", "2000:0")
    for cmd in (
        [str(native), str(data), *PROFILE, "exercise", "0", "program", *bad, "--", *GRID],
        [str(rust), "program", str(native), str(data), *PROFILE, "exercise", *bad, "--", *GRID],
    ):
        result = subprocess.run(cmd, cwd=data, capture_output=True, timeout=4)
        assert result.returncode and not result.stdout
    print(json.dumps({"scope": "pulse-synthetic-control-v1", "profiles": 1, "native_programs": 3,
                      "matched_direct_and_rust_records": 8, "start_and_stop_boundaries_verified": True,
                      "invalid_schedule_refused_without_output": True, "manifest_sha256": pin,
                      "clinical_validation": False}, sort_keys=True))


if __name__ == "__main__":
    main()
