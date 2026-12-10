#!/usr/bin/env python3
"""Check three trusted local native P01 receipts, not release authorization."""

import argparse
import json
import os
from pathlib import Path
import re
import stat
import sys


MAX_RECORD = 64 * 1024
PLATFORM_SCHEMA = "simumonde-p01-platform-evidence-v1"
CANDIDATE_SCHEMA = "simumonde-p01-candidate-evidence-v1"
SCOPE = "fictional-runtime-qualification"
PUBLICATION = "not-authorized-by-this-record"
TARGETS = (
    "aarch64-apple-darwin",
    "x86_64-pc-windows-msvc",
    "x86_64-unknown-linux-gnu",
)
DIGESTS = ("kit_sha256", "runtime_sha256", "binary_sha256")
TARGET_KEYS = {"target", *DIGESTS}
PLATFORM_KEYS = TARGET_KEYS | {"schema", "revision", "calculated_signed_nmol", "exact_restart_suffix_steps", "scope"}
CANDIDATE_KEYS = {"schema", "revision", "scope", "publication_status", "targets"}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(value):
    return isinstance(value, str) and re.fullmatch(r"[0-9a-f]{64}", value) is not None


def canonical(record):
    return (json.dumps(record, sort_keys=True, separators=(",", ":"), ensure_ascii=True, allow_nan=False)
            + "\n").encode("ascii")


def decode_record(raw):
    require(0 < len(raw) <= MAX_RECORD, "record length outside bounds")
    try:
        record = json.loads(raw.decode("ascii"))
        require(canonical(record) == raw, "noncanonical JSON")
    except RecursionError as error:
        raise ValueError("JSON too deeply nested") from error
    require(isinstance(record, dict), "record must be an object")
    return record


def read_record_bytes(path):
    path = Path(path)
    require(stat.S_ISREG(path.lstat().st_mode), "record must be a regular file")
    flags = os.O_RDONLY | getattr(os, "O_BINARY", 0) | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0)
    with os.fdopen(os.open(path, flags), "rb") as source:
        observed = os.fstat(source.fileno())
        require(stat.S_ISREG(observed.st_mode) and 0 < observed.st_size <= MAX_RECORD,
                "record is empty, oversized, or not regular")
        raw = source.read(MAX_RECORD + 1)
    require(len(raw) == observed.st_size, "record changed size while reading")
    return raw


def read_record(path):
    return decode_record(read_record_bytes(path))


def check_header(record, keys, schema, revision):
    require(re.fullmatch(r"[0-9a-f]{40}|[0-9a-f]{64}", revision), "expected revision must be full lowercase Git hex")
    require(set(record) == keys, "unexpected record keys")
    require(record["schema"] == schema and record["scope"] == SCOPE, "schema or scope mismatch")
    require(record["revision"] == revision, "revision mismatch")


def check_target(record):
    require(isinstance(record, dict) and TARGET_KEYS <= set(record), "malformed target entry")
    require(record["target"] in TARGETS, "unexpected target")
    require(all(digest(record[key]) for key in DIGESTS), "invalid target digest")


def exact_integers(value, expected):
    return isinstance(value, list) and all(type(item) is int for item in value) and value == expected


def assemble(paths, expected_revision):
    require(len(paths) == len(TARGETS), "exactly three platform receipts required")
    entries = {}
    for path in paths:
        record = read_record(path)
        check_header(record, PLATFORM_KEYS, PLATFORM_SCHEMA, expected_revision)
        check_target(record)
        require(exact_integers(record["calculated_signed_nmol"], [0, 4, -4]), "calculated qualification incomplete")
        require(exact_integers(record["exact_restart_suffix_steps"], [1, 2]), "restart qualification incomplete")
        target = record["target"]
        require(target not in entries, "duplicate target")
        entries[target] = {key: record[key] for key in TARGET_KEYS}
    require(tuple(sorted(entries)) == TARGETS, "target matrix incomplete")
    return {
        "schema": CANDIDATE_SCHEMA, "revision": expected_revision, "scope": SCOPE,
        "publication_status": PUBLICATION, "targets": [entries[target] for target in TARGETS],
    }


def validate_matrix(raw, expected_revision):
    record = decode_record(raw)
    check_header(record, CANDIDATE_KEYS, CANDIDATE_SCHEMA, expected_revision)
    require(record["publication_status"] == PUBLICATION, "unexpected publication status")
    targets = record["targets"]
    require(isinstance(targets, list) and len(targets) == len(TARGETS), "target matrix incomplete")
    for entry in targets:
        check_target(entry)
        require(set(entry) == TARGET_KEYS, "unexpected target entry keys")
    require(tuple(entry["target"] for entry in targets) == TARGETS,
            "target matrix missing, repeated or unsorted")
    return record


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("records", type=Path, nargs=3)
    parser.add_argument("--expect-revision", required=True)
    args = parser.parse_args()
    try:
        result = assemble(args.records, args.expect_revision)
    except (OSError, ValueError) as error:
        parser.exit(1, f"P01 candidate evidence rejected: {error}\n")
    sys.stdout.buffer.write(canonical(result))


if __name__ == "__main__":
    main()
