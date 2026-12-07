#!/usr/bin/env python3
"""Compare archived case 38 with the neutral Rust checkpoint transaction."""
import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import tempfile
import zipfile

HERE = Path(__file__).resolve().parent
REFERENCE_SHA = "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab"
MAX_ARCHIVE = 2 * 1024 * 1024
PREFIX = "SimuMonde-v0.4.126/"
START, END = "reference-case38-start", "reference-case38-end"
CASE_NAME = "partial kernel mutation is rolled back before persistence; key remains reusable"
PROJECTION = ("failure-observed\ttrue", "state-restored\ttrue", "same-key-applied\ttrue", "result\t7")


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def extract_pinned(path, target):
    metadata = path.lstat()
    require(stat.S_ISREG(metadata.st_mode) and 0 < metadata.st_size <= MAX_ARCHIVE,
            "reference archive is not a bounded ordinary file")
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_BINARY", 0)
    with os.fdopen(os.open(path, flags), "rb") as stream:
        require(os.path.samestat(metadata, os.fstat(stream.fileno())),
                "reference archive changed before read")
        data = stream.read(MAX_ARCHIVE + 1)
    require(len(data) == metadata.st_size and hashlib.sha256(data).hexdigest() == REFERENCE_SHA,
            "reference archive does not match pinned v0.4.126")
    names = set()
    original = "tests/command-receipts.test.mjs"
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        for entry in archive.infolist():
            if not entry.filename.startswith(PREFIX):
                continue
            name = entry.filename[len(PREFIX):]
            if name != original and re.fullmatch(r"(?:src|outils)/[a-z][a-z0-9-]*\.mjs", name) is None:
                continue
            require(name not in names and 0 < entry.file_size <= 256 * 1024
                    and stat.S_IFMT(entry.external_attr >> 16) in (0, stat.S_IFREG),
                    "malformed historical module inventory")
            names.add(name)
            destination = target / name
            destination.parent.mkdir(exist_ok=True)
            with archive.open(entry) as source:
                contents = source.read(256 * 1024 + 1)
            require(len(contents) == entry.file_size, "historical member length mismatch")
            destination.write_bytes(contents)
    require({original, "src/core.mjs", "outils/backend.mjs"} <= names, "missing historical entry point")
    return original


def parse_projection(output, *, plain):
    require(len(output) <= 32768, "rollback witness is too large")
    lines = output.decode("utf-8").splitlines()
    require(lines.count(START) == lines.count(END) == 1, "rollback witness markers are missing or duplicated")
    start, end = lines.index(START), lines.index(END)
    require(start < end and (not plain or (start == 0 and end == len(lines) - 1)),
            "unexpected rollback witness framing")
    result = tuple(lines[start + 1:end])
    require(result == PROJECTION, "historical rollback projection differs")
    return ("\n".join(result) + "\n").encode("ascii")


def reproduce(archive, node, cargo):
    executable_node, executable_cargo = shutil.which(node), shutil.which(cargo)
    require(executable_node and executable_cargo, "trusted Node and Cargo executables are required")
    node_path, cargo_path = Path(executable_node).absolute(), Path(executable_cargo).absolute()
    env = {key: value for key, value in os.environ.items() if not key.upper().startswith("NODE_")}
    version = subprocess.check_output((node_path, "--version"), env=env, timeout=8).decode("ascii").strip()
    require(re.fullmatch(r"v24\.[0-9]+\.[0-9]+", version) is not None, "Node.js 24 is required")
    with tempfile.TemporaryDirectory(prefix="simumonde-legacy-case38-") as directory:
        root = Path(directory)
        original = extract_pinned(archive, root)
        env_node = env | {key: directory for key in ("TMPDIR", "TMP", "TEMP")}
        result = subprocess.check_output((node_path, "--test", "--test-reporter=tap",
                                          "--test-name-pattern=^" + CASE_NAME + "$", original),
                                         cwd=root, env=env_node, timeout=15, stderr=subprocess.PIPE)
        require(len(result) < 32768 and b"\n# pass 1" in result and b"\n# fail 0" in result,
                "original archived case 38 did not pass exactly once")
        probe = root / "projection.mjs"
        probe.write_bytes((HERE / "run-archived-receipts-case38.mjs").read_bytes())
        legacy = subprocess.check_output((node_path, probe), cwd=root, env=env_node, timeout=15,
                                         stderr=subprocess.PIPE)
        native = subprocess.check_output(
            (cargo_path, "test", "--locked", "--offline", "-p", "simumonde-core",
             "--test", "reference_receipts_case38", "--", "--exact", "archive_case_38_rollback_projection", "--nocapture"),
            cwd=HERE.parent, env=env | {"CARGO_NET_OFFLINE": "true"}, timeout=150,
        )
        projected = parse_projection(legacy, plain=True)
        require(parse_projection(native, plain=False) == projected, "native rollback projection differs")
    return {"case": 38, "archive_sha256": REFERENCE_SHA, "projection_sha256": hashlib.sha256(projected).hexdigest(),
            "scope": "neutral-transaction-rollback-only-not-historical-economy-or-http",
            "node": version, "original_archived_case_passed": True, "native_reopen_and_replay_passed": True}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", required=True, type=Path)
    parser.add_argument("--node", default="node")
    parser.add_argument("--cargo", default="cargo")
    args = parser.parse_args()
    try:
        witness = reproduce(args.archive, args.node, args.cargo)
    except (OSError, ValueError, zipfile.BadZipFile, subprocess.SubprocessError) as error:
        parser.exit(1, f"archived rollback verification refused: {error}\n")
    print(json.dumps(witness, sort_keys=True))


if __name__ == "__main__":
    main()
