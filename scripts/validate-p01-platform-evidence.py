#!/usr/bin/env python3
"""Project an explicitly trusted native P01 report into offline platform evidence."""

import argparse
import json
import math
import os
from pathlib import Path
import re
import stat
import sys

LIMIT = 1024 * 1024
TARGETS = (
    "x86_64-unknown-linux-gnu",
    "x86_64-pc-windows-msvc",
    "aarch64-apple-darwin",
)
REPORT_SCHEMA = "simumonde-p01-installed-acceptance-v1"
RECEIPT_SCHEMA = "simumonde-p01-recipient-receipt-v1"
OUTPUT_SCHEMA = "simumonde-p01-platform-evidence-v1"
SCOPE = "fictional-runtime-qualification"
REVISION = re.compile(r"[a-f0-9]{40}|[a-f0-9]{64}")
DIGEST = re.compile(r"[a-f0-9]{64}")


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def reject_constant(_):
    raise ValueError("nonfinite JSON value")


def finite_number(text):
    number = float(text)
    require(math.isfinite(number), "nonfinite JSON value")
    return number


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, "duplicate JSON key")
        result[key] = value
    return result


def read_bounded(path):
    require(stat.S_ISREG(path.lstat().st_mode), "report must be a regular file, not a link")
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0)
    flags |= getattr(os, "O_BINARY", 0)
    with os.fdopen(os.open(path, flags), "rb") as source:
        info = os.fstat(source.fileno())
        require(stat.S_ISREG(info.st_mode) and 0 < info.st_size <= LIMIT,
                "report is empty, oversized, or not regular")
        data = source.read(LIMIT + 1)
    require(len(data) == info.st_size, "report size changed during reading")
    return data


def digest(record, key):
    value = record.get(key)
    require(isinstance(value, str) and DIGEST.fullmatch(value),
            f"invalid lowercase SHA-256 in {key}")
    return value


def exact_int_list(value, expected):
    return isinstance(value, list) and all(type(item) is int for item in value) and value == expected


def validate(raw, expected_revision, expected_target):
    """Check internal consistency only. This does not authenticate a CI run."""
    require(isinstance(expected_revision, str) and REVISION.fullmatch(expected_revision),
            "expected revision must be a full lowercase Git SHA")
    require(expected_target in TARGETS, "unsupported native report target")
    require(0 < len(raw) <= LIMIT, "report is empty or oversized")

    report = json.loads(raw.decode("utf-8"), object_pairs_hook=unique_object,
                        parse_constant=reject_constant, parse_float=finite_number)
    require(isinstance(report, dict) and report.get("schema") == REPORT_SCHEMA
            and report.get("scope") == SCOPE, "unexpected report schema or scope")
    require(report.get("revision") == expected_revision, "report revision differs from expected revision")
    require(report.get("target") == expected_target, "report target differs from expected native target")
    directional = report.get("directional_inert_advection_row")
    require(isinstance(directional, str) and bool(directional.strip()),
            "report lacks a directional inert advection observation")
    archive_digest = digest(report, "archive_sha256")
    binary_digest = digest(report, "binary_sha256")

    receipt = report.get("recipient_kit_receipt")
    require(isinstance(receipt, dict) and receipt.get("schema") == RECEIPT_SCHEMA
            and receipt.get("scope") == SCOPE, "unexpected recipient receipt schema or scope")
    require(receipt.get("accepted") is True and receipt.get("installed") is True,
            "receipt does not record accepted and installed")
    require(receipt.get("revision") == expected_revision and receipt.get("target") == expected_target,
            "recipient receipt revision or target does not match the report")
    require(digest(receipt, "runtime_sha256") == archive_digest
            and digest(receipt, "binary_sha256") == binary_digest,
            "recipient receipt runtime or binary digest does not match the report")
    kit_digest = digest(receipt, "kit_sha256")
    signed = [0, 4, -4]
    splits = [1, 2]
    require(exact_int_list(receipt.get("calculated_signed_nmol"), signed),
            "receipt does not record the exact synthetic signed transfer check")
    require(exact_int_list(receipt.get("exact_restart_suffix_steps"), splits),
            "receipt does not record both exact restart checks")
    # When detailed qualifier reports are retained, any repeated binary
    # fingerprint must also name the binary in this report.
    if "reports" in report:
        details = report["reports"]
        require(isinstance(details, dict), "malformed detailed reports")
        for record in details.values():
            require(isinstance(record, dict), "malformed detailed report")
            if "binary_sha256" in record:
                require(digest(record, "binary_sha256") == binary_digest,
                        "detailed report binary digest does not match")

    return {
        "schema": OUTPUT_SCHEMA,
        "revision": expected_revision,
        "target": expected_target,
        "kit_sha256": kit_digest,
        "runtime_sha256": archive_digest,
        "binary_sha256": binary_digest,
        "calculated_signed_nmol": signed,
        "exact_restart_suffix_steps": splits,
        "scope": SCOPE,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__, epilog=(
        "Requires an independently trusted report. This tool neither accesses "
        "GitHub nor attests that a CI run occurred."
    ))
    parser.add_argument("report", type=Path, help="local native installed-acceptance JSON report")
    parser.add_argument("--expect-revision", required=True, help="full expected Git SHA")
    parser.add_argument("--expect-target", required=True, choices=TARGETS)
    args = parser.parse_args()
    try:
        result = validate(read_bounded(args.report), args.expect_revision, args.expect_target)
    except (OSError, ValueError, RecursionError) as error:
        parser.exit(1, f"P01 platform evidence failed: {error}\n")
    sys.stdout.buffer.write((json.dumps(result, sort_keys=True, separators=(",", ":"), ensure_ascii=True) + "\n").encode("ascii"))


if __name__ == "__main__":
    main()
