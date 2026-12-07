#!/usr/bin/env python3
"""Check an exact recorded CellML feed-forward receipt without opening a native solver."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import tempfile

PIN = re.compile(r"[a-f0-9]{64}", re.ASCII)
BINARY_LIMIT = 8 * 1024 * 1024
REQUEST_LIMIT = 1200
RESULT_LIMIT = 3 * 32768 + 1400
BOUND = 4096


def require(condition, message):
    if not condition:
        raise ValueError(message)


def pinned_file(path, expected, limit):
    require(PIN.fullmatch(expected) is not None, "invalid expected SHA-256")
    before = path.lstat()
    require(stat.S_ISREG(before.st_mode) and not getattr(before, "st_file_attributes", 0) & 0x400
            and 0 < before.st_size <= limit, "expected a bounded ordinary input file")
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_BINARY", 0)
    with os.fdopen(os.open(path, flags), "rb") as stream:
        current = os.fstat(stream.fileno())
        require(os.path.samestat(before, current) and stat.S_ISREG(current.st_mode)
                and current.st_size == before.st_size, "input changed during opening")
        data = stream.read(limit + 1)
    require(len(data) == before.st_size and hashlib.sha256(data).hexdigest() == expected,
            "input bytes differ from the independently pinned SHA-256")
    return data


def verify(args):
    a, b = args.source_bundle_sha256, args.target_bundle_sha256
    require(PIN.fullmatch(a) and PIN.fullmatch(b) and a != b,
            "expected two distinct independently trusted bundle digests")
    request = pinned_file(args.request, args.request_sha256, REQUEST_LIMIT)
    result = pinned_file(args.result, args.result_sha256, RESULT_LIMIT)
    binary = pinned_file(args.binary, args.binary_sha256, BINARY_LIMIT)
    frame = (f"simumonde-cellml-feedforward-audit-v1\nsource-bundle-sha256\t{a}\n"
             f"target-bundle-sha256\t{b}\nrequest-begin\n").encode("ascii")
    frame += request + b"result-begin\n" + result
    with tempfile.TemporaryDirectory(prefix="simumonde-feedforward-verify-") as directory:
        root = Path(directory)
        tool = root / ("auditor.exe" if os.name == "nt" else "auditor")
        tool.write_bytes(binary)
        tool.chmod(0o700)
        env = {"PATH": "", "HOME": str(root), "LC_ALL": "C"}
        if os.name == "nt" and "SystemRoot" in os.environ:
            env["SystemRoot"] = os.environ["SystemRoot"]
        with tempfile.TemporaryFile(dir=root) as out, tempfile.TemporaryFile(dir=root) as err:
            completed = subprocess.run(
                [tool, "cellml-feedforward-audit-stdin"], input=frame, cwd=root, env=env,
                stdout=out, stderr=err, timeout=15, check=False,
            )
            out.seek(0)
            report = out.read(BOUND + 1)
            err.seek(0)
            require(completed.returncode == 0 and not err.read(1) and 0 < len(report) <= BOUND,
                    "pinned auditor refused the submitted request and result")
    require(report.endswith(b"\n"), "invalid audit summary")
    lines = report.decode("ascii").splitlines()
    require(len(lines) == 4 and lines[0] ==
            "simumonde-cellml-feedforward-audit-result-v1\tstructure-and-arithmetic-only\t"
            "no-native-execution-no-authentication" and lines[1] == f"bundles\t{a}\t{b}",
            "unexpected audit summary")
    handoff = re.fullmatch(r"handoff\t([1-9][0-9]{0,4})\t(dimensionless|l)-micros\t(0|-?[1-9][0-9]{0,9})", lines[2])
    samples = re.fullmatch(r"samples\t([1-9][0-9]?)\t([1-9][0-9]?)\t(0|[1-9][0-9]?)", lines[3])
    require(handoff is not None and samples is not None, "missing hand-off or sample counts")
    time, unit, value = handoff.groups()
    point, micros = int(time), int(value)
    n, m, c = map(int, samples.groups())
    require(point <= 4000 and abs(micros) <= 2_000_000_000 and (unit!="l" or micros>=0)
            and 2 <= n <= 65 and 2 <= m <= 65 and c in (0, m), "audit summary outside contract")
    return {"schema": "simumonde-cellml-feedforward-pinned-receipt-audit-v1",
            "auditor_sha256": args.binary_sha256, "request_sha256": args.request_sha256,
            "result_sha256": args.result_sha256, "source_bundle_sha256": a, "target_bundle_sha256": b,
            "handoff_ms": point, "transfer_unit": unit, "transfer_micros": micros,
            **({"transfer_dimensionless_micros":micros} if unit=="dimensionless" else
               {"transferred_microlitres":micros}),
            "source_samples": n, "target_samples": m, "control_samples": c,
            "native_executed": False, "result_authenticated": False, "clinical_validation": False}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("binary", "request", "result"):
        parser.add_argument(f"--{name}", type=Path, required=True)
        parser.add_argument(f"--{name}-sha256", required=True)
    parser.add_argument("--source-bundle-sha256", required=True)
    parser.add_argument("--target-bundle-sha256", required=True)
    try:
        record = verify(parser.parse_args())
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        parser.exit(2, f"feed-forward receipt refused: {error}\n")
    print(json.dumps(record, sort_keys=True))


if __name__ == "__main__":
    main()
