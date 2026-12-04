#!/usr/bin/env python3
"""Compare the pinned historical scheduler with the isolated Rust clock."""
import argparse
import hashlib
import io
import json
import math
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import zipfile

HERE = Path(__file__).resolve().parent
REFERENCE_SHA = "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab"
ARCHIVE_LIMIT = 2 * 1024 * 1024
MODULE = "SimuMonde-v0.4.126/src/scheduler.mjs"
RECEIPT_MODULE = "SimuMonde-v0.4.126/outils/command-receipts.mjs"
MODULE_LIMIT = 65536
SCHEMA = "schema=simumonde-clock-absolute-v1"
HEADER = ("op", "now_ms", "batch", "ticks", "last_batch", "debt_ms", "overdue_ms",
          "dropped_ms", "gap_events", "catch_up_events")
NORMAL = [100, 4, 1000, 2000]
BOUND = [100, 3, 1000, 1200]


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def pinned_reference_module(path, name):
    require(name in {MODULE, RECEIPT_MODULE}, "module outside the fixed historical proof inventory")
    entry = path.lstat()
    require(stat.S_ISREG(entry.st_mode) and 0 < entry.st_size <= ARCHIVE_LIMIT,
            "reference archive is not a bounded ordinary file")
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_BINARY", 0)
    with os.fdopen(os.open(path, flags), "rb") as stream:
        state = os.fstat(stream.fileno())
        require(stat.S_ISREG(state.st_mode) and os.path.samestat(entry, state)
                and 0 < state.st_size <= ARCHIVE_LIMIT, "reference archive changed before read")
        raw = stream.read(ARCHIVE_LIMIT + 1)
    require(len(raw) == state.st_size and hashlib.sha256(raw).hexdigest() == REFERENCE_SHA,
            "reference archive does not match the pinned v0.4.126 bytes")
    with zipfile.ZipFile(io.BytesIO(raw)) as archive:
        members = [x for x in archive.infolist() if x.filename == name]
        require(len(members) == 1, "pinned scheduler member unavailable")
        member = members[0]
        require(not member.is_dir() and 0 < member.file_size <= MODULE_LIMIT
                and stat.S_IFMT(member.external_attr >> 16) in (0, stat.S_IFREG),
                "scheduler member is not a bounded ordinary source file")
        with archive.open(member) as module:
            source = module.read(MODULE_LIMIT + 1)
        require(len(source) == member.file_size, "scheduler member length mismatch")
    return source


def pinned_scheduler(path):
    return pinned_reference_module(path, MODULE)


def request_cases():
    def advance(times):
        return [("advance", t) for t in times]

    return {
        "246": [(NORMAL, advance((0, 30, 105, 305)))],
        "247": [(BOUND, advance((0, 5000, 5025)))],
        "248": [(NORMAL, [("advance", 0), ("advance", 100), ("pause", 11000),
                          ("freeze", 11001), ("advance", 11051), ("advance", 11101),
                          ("reset", 20000), ("advance", 20100)])],
        "249": [(NORMAL, advance(range(0, 10001, 100))),
                (NORMAL, advance(range(0, 10001, 50)))],
    }


def parse_trace(raw, operations):
    rows = raw.decode("ascii").splitlines()
    require(rows[:2] == [SCHEMA, "\t".join(HEADER)] and len(rows) == len(operations) + 2,
            "clock trace schema or row count differs")
    answer = []
    for line, (op, now) in zip(rows[2:], operations, strict=True):
        cols = line.split("\t")
        require(len(cols) == len(HEADER) and cols[0] == op and float(cols[1]) == now,
                "clock trace operation or timestamp differs")
        ints = (2, 3, 4, 8, 9)
        require(all(re.fullmatch(r"(?:0|[1-9][0-9]*)", cols[i]) for i in ints),
                "noncanonical clock counter in trace")
        numerics = [int(cols[i]) if i in ints else float(cols[i]) for i in range(1, len(cols))]
        require(all(math.isfinite(x) and x >= 0 for x in numerics), "invalid clock value in trace")
        answer.append([op, *numerics])
    return answer


def check_bounds(case, traces):
    def pick(row, key):
        return row[HEADER.index(key)]

    rows = traces[0]
    if case == "246":
        require([pick(x, "batch") for x in rows] == [0, 0, 1, 2]
                and pick(rows[-1], "ticks") == 3 and pick(rows[-1], "debt_ms") == 5,
                "irregular wake witness is not the historical test case")
    elif case == "247":
        capped = rows[1]
        require(pick(capped, "batch") == 3 and pick(capped, "debt_ms") == 700
                and pick(capped, "overdue_ms") == 600 and pick(capped, "gap_events") == 1
                and pick(capped, "dropped_ms") == 4000 and pick(capped, "catch_up_events") == 1
                and pick(rows[-1], "ticks") == 6, "catch-up witness is not the historical test case")
    elif case == "248":
        require([pick(x, "batch") for x in rows] == [0, 1, 0, 0, 0, 1, 0, 1]
                and pick(rows[6], "ticks") == 0 and pick(rows[-1], "ticks") == 1,
                "pause/resume/reset witness is not the historical test case")
    elif case == "249":
        require(all(pick(x[-1], "ticks") == 100 for x in traces)
                and traces[0][-1] == traces[1][-1],
                "equivalent fixed-clock wake paths have different terminal counters")


def run_reference(path, binary, node):
    source = pinned_scheduler(path)
    binary = binary.absolute()
    require(binary.is_file() and not binary.is_symlink(), "provide a trusted native clock executable")
    node_path = Path(shutil.which(node) or "").resolve(strict=True)
    require(node_path.is_file(), "provide a trusted Node.js 24 executable")
    env = {key: value for key, value in os.environ.items()
           if key.upper() not in ("NODE_OPTIONS", "NODE_PATH")}
    version = subprocess.check_output((node_path, "--version"), env=env, timeout=8).decode("ascii").strip()
    require(re.fullmatch(r"v24\.[0-9]+\.[0-9]+", version) is not None, "Node.js 24 is required")
    with tempfile.TemporaryDirectory(prefix="simumonde-archived-clock-") as directory:
        work = Path(directory)
        module = work / "scheduler.mjs"
        module.write_bytes(source)
        helper = HERE / "run-archived-clock-reference.mjs"
        request = work / "clock-request.json"
        matches = {}
        for case, scenarios in request_cases().items():
            traces = []
            for config, operations in scenarios:
                raw_request = json.dumps({"config": config, "rows": operations}, separators=(",", ":"))
                request.write_text(raw_request, encoding="ascii")
                js = subprocess.check_output((node_path, helper, module, request), cwd=work, env=env, timeout=12)
                rows = "".join(f"{op}\t{now}\n" for op, now in operations).encode("ascii")
                native = subprocess.check_output((binary, "inspect-absolute", *map(str, config)),
                                                 input=rows, cwd=work, env=env, timeout=12)
                old = parse_trace(js, operations)
                new = parse_trace(native, operations)
                for i, (left, right) in enumerate(zip(old, new, strict=True), start=1):
                    require(left == right, f"case {case}, row {i}: native clock counters differ from archive")
                traces.append(new)
            check_bounds(case, traces)
            trace_bytes = json.dumps(traces, separators=(",", ":"), allow_nan=False).encode("ascii")
            matches[case] = {"cases": len(traces), "rows": sum(map(len, traces)),
                             "trace_sha256": hashlib.sha256(trace_bytes).hexdigest()}
        encoded = json.dumps(matches, sort_keys=True, separators=(",", ":")).encode("ascii")
        return {"schema": "simumonde-archived-clock-differential-v1",
                "reference_sha256": REFERENCE_SHA, "node": version,
                "archived_scheduler_sha256": hashlib.sha256(source).hexdigest(),
                "comparison": "exact-in-memory-fixed-clock-counters",
                "cases": matches, "case_summary_sha256": hashlib.sha256(encoded).hexdigest(),
                "scope": "scheduler-only-not-world-or-legacy-persistence",
                "unchanged_coverage": True}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", required=True, type=Path)
    parser.add_argument("--binary", required=True, type=Path, help="already trusted native simumonde-clock")
    parser.add_argument("--node", default="node")
    args = parser.parse_args()
    try:
        result = run_reference(args.archive, args.binary, args.node)
    except (OSError, ValueError, OverflowError, zipfile.BadZipFile, subprocess.SubprocessError) as error:
        parser.exit(1, f"archived clock verification refused: {error}\n")
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
