#!/usr/bin/env python3
"""Compare historical receipt retention to the actual neutral Rust store."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import runpy
import shutil
import subprocess
import tempfile
import zipfile

HERE = Path(__file__).resolve().parent
START = "reference-case37-start"
END = "reference-case37-end"
CAP = 1024
PREAMBLE = ["schema=simumonde-receipt-case37-v1", f"limit\t{CAP}", f"retained\t{CAP}",
            "oldest-replays\tfalse", "roundtrip-equal\ttrue", "duplicate-rejected\ttrue"]
MAX_TRACE = 128 * 1024
TEST_NAME = "archive_case_37_retention_projection"


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def parse_trace(raw, *, standalone):
    require(len(raw) <= MAX_TRACE, "receipt witness exceeds bounded output")
    lines = raw.decode("ascii").splitlines()
    require(lines.count(START) == lines.count(END) == 1, "receipt witness markers missing or duplicated")
    start, end = lines.index(START), lines.index(END)
    require(start < end and (not standalone or (start == 0 and end == len(lines) - 1)),
            "unexpected output outside witness markers")
    witness = lines[start + 1:end]
    require(len(witness) == len(PREAMBLE) + CAP and witness[:len(PREAMBLE)] == PREAMBLE,
            "receipt retention or restoration summary differs")
    for value, row in enumerate(witness[len(PREAMBLE):], start=1):
        require(row == f"row\ttransaction-{value:08d}\t{value}",
                f"receipt order or retained value differs at index {value}")
    return ("\n".join(witness) + "\n").encode("ascii")


def reproduce(archive, cargo, node):
    reference = runpy.run_path(str(HERE / "verify-archived-clock-differential.py"))
    member = reference["pinned_reference_module"](archive, reference["RECEIPT_MODULE"])
    member_sha = hashlib.sha256(member).hexdigest()
    node_path = Path(shutil.which(node) or "").resolve(strict=True)
    require(node_path.is_file(), "provide a trusted Node.js 24 executable")
    cargo_executable = shutil.which(os.fspath(cargo))
    require(cargo_executable, "provide a trusted Cargo executable")
    # Keep the executable name intact when it is a rustup proxy.
    cargo_path = Path(cargo_executable).absolute()
    env = {key: value for key, value in os.environ.items()
           if key.upper() not in ("NODE_OPTIONS", "NODE_PATH")}
    version = subprocess.check_output((node_path, "--version"), env=env, timeout=8).decode("ascii").strip()
    require(re.fullmatch(r"v24\.[0-9]+\.[0-9]+", version) is not None, "Node.js 24 is required")
    with tempfile.TemporaryDirectory(prefix="simumonde-historical-receipts-") as directory:
        work = Path(directory)
        module = work / "command-receipts.mjs"
        module.write_bytes(member)
        js = subprocess.check_output((node_path, HERE / "run-archived-receipts-case37.mjs", module),
                                     cwd=work, env=env, timeout=15)
        native = subprocess.check_output(
            (cargo_path, "test", "--locked", "--offline", "-p", "simumonde-core",
             "--test", "reference_receipts_case37", "--", "--exact", TEST_NAME, "--nocapture"),
            cwd=HERE.parent, env=env | {"CARGO_NET_OFFLINE": "true"}, timeout=150,
        )
        projected = parse_trace(js, standalone=True)
        require(parse_trace(native, standalone=False) == projected,
                "the actual native receipt projection differs from the archived result")
    return {"schema": "simumonde-archived-receipts-case37-v1", "case": 37,
            "reference_sha256": reference["REFERENCE_SHA"],
            "archived_module_sha256": member_sha, "projection_sha256": hashlib.sha256(projected).hexdigest(),
            "limit": CAP, "retained": CAP, "evicted_oldest": True,
            "roundtrip_equal": True, "duplicate_rejected": True, "node": version,
            "scope": "receipt-retention-and-typed-restore-only-not-json-digests-http-or-world"}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", required=True, type=Path)
    parser.add_argument("--node", default="node")
    parser.add_argument("--cargo", default="cargo")
    args = parser.parse_args()
    try:
        witness = reproduce(args.archive, args.cargo, args.node)
    except (OSError, ValueError, zipfile.BadZipFile, subprocess.SubprocessError) as error:
        parser.exit(1, f"archived receipt verification refused: {error}\n")
    print(json.dumps(witness, sort_keys=True))


if __name__ == "__main__":
    main()
