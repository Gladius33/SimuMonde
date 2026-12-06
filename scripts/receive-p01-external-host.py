#!/usr/bin/env python3
"""Verify a pinned archive for the fictional P01 and neutral-core host."""

import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import re
import stat
import zipfile


TARGETS = {
    "x86_64-unknown-linux-gnu": "external-p01-demo",
    "aarch64-apple-darwin": "external-p01-demo",
    "x86_64-pc-windows-msvc": "external-p01-demo.exe",
}
LIMIT = 16 * 1024 * 1024
META_LIMIT = 8192
STAMP = (1980, 1, 1, 0, 0, 0)
PUBLICATION = "not-authorized-by-this-record"
TOP_TRUE = ("independent_leaves", "late_batch_rollback", "receipt_replayed_without_mutation",
            "restart_exact")
AUTHORED_TRUE = ("branch_final_differs", "branch_prefix_equal", "exact_restart",
                 "late_overrun_atomic", "source_file_deleted_before_execution")
FIELDS = {"authored", "compiler", "core_sdk_sha256", "host_binary_sha256", "model_sha256",
          "p01_sdk_sha256", "publication_status", "revision", "schema", "scope", "target",
          "ticks", *TOP_TRUE}


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def canonical(record):
    return (json.dumps(record, sort_keys=True, separators=(",", ":"), ensure_ascii=True,
                       allow_nan=False) + "\n").encode("ascii")


def hex_digest(value, pattern=r"[a-f0-9]{64}"):
    return isinstance(value, str) and re.fullmatch(pattern, value) is not None


def read_archive(path):
    before = path.lstat()
    require(stat.S_ISREG(before.st_mode), "archive must be a regular file")
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_BINARY", 0)
    flags |= getattr(os, "O_NONBLOCK", 0)
    with os.fdopen(os.open(path, flags), "rb") as source:
        after = os.fstat(source.fileno())
        require(stat.S_ISREG(after.st_mode) and os.path.samestat(before, after)
                and 0 < after.st_size <= LIMIT + 4 * META_LIMIT, "archive identity or size refused")
        raw = source.read(after.st_size + 1)
    require(len(raw) == after.st_size, "archive length changed while reading")
    return raw


def member_spec(name, binary):
    result = zipfile.ZipInfo(name, date_time=STAMP)
    result.create_system = 3
    result.external_attr = (0o100755 if name == binary else 0o100644) << 16
    return result


def zip_bytes(files, binary):
    result = io.BytesIO()
    with zipfile.ZipFile(result, "w", compression=zipfile.ZIP_STORED) as target:
        for name, payload in sorted(files.items()):
            target.writestr(member_spec(name, binary), payload)
    return result.getvalue()


def validate_evidence(raw, binary, revision, target):
    value = json.loads(raw.decode("ascii"))
    require(isinstance(value, dict) and set(value) == FIELDS and canonical(value) == raw,
            "noncanonical evidence or unexpected keys")
    require(value["schema"] == "simumonde-p01-external-integration-evidence-v1"
            and value["scope"] == "fictional-runtime-qualification"
            and value["publication_status"] == PUBLICATION
            and value["revision"] == revision and value["target"] == target,
            "evidence scope, revision or target refused")
    require(isinstance(value["compiler"], str) and re.fullmatch(
        r"rustc [0-9]+\.[0-9]+\.[0-9]+ \([a-f0-9]+ [0-9-]+\)", value["compiler"]),
        "unsupported compiler identity")
    require(all(hex_digest(value[key]) for key in
                ("core_sdk_sha256", "host_binary_sha256", "model_sha256", "p01_sdk_sha256"))
            and value["host_binary_sha256"] == sha(binary), "binary or SDK digest refused")
    require(isinstance(value["ticks"], list) and all(type(tick) is int for tick in value["ticks"])
            and value["ticks"] == [0, 2, 2, 4] and all(value[key] is True for key in TOP_TRUE),
            "expected replay, time and atomicity evidence is absent")
    authored = value["authored"]
    require(isinstance(authored, dict) and set(authored) == {"phases", "model_sha256", *AUTHORED_TRUE}
            and type(authored["phases"]) is int and authored["phases"] == 6
            and hex_digest(authored["model_sha256"])
            and all(authored[key] is True for key in AUTHORED_TRUE), "authored evidence is incomplete")
    return value


def verify(path, expect_sha256, revision, target):
    require(hex_digest(expect_sha256) and hex_digest(revision, r"[a-f0-9]{40}|[a-f0-9]{64}"),
            "expected full lowercase revision and archive SHA-256")
    require(target in TARGETS, "unsupported trusted target")
    raw = read_archive(path)
    require(sha(raw) == expect_sha256, "archive SHA-256 differs from the trusted pin")
    binary = TARGETS[target]
    with zipfile.ZipFile(io.BytesIO(raw)) as archive:
        members = archive.infolist()
        require([entry.filename for entry in members] == sorted(
            ("EXAMPLE.tsv", "HOST-EVIDENCE.json", "README.txt", binary)), "unexpected ZIP members")
        files = {}
        for entry in members:
            name = entry.filename
            ceiling = LIMIT if name == binary else META_LIMIT
            require(entry.compress_type == zipfile.ZIP_STORED
                    and entry.flag_bits == 0
                    and 0 < entry.compress_size == entry.file_size <= ceiling
                    and entry.external_attr == member_spec(name, binary).external_attr,
                    "member metadata or size refused")
            files[name] = archive.read(entry)
    require(zip_bytes(files, binary) == raw, "noncanonical ZIP bytes")
    return validate_evidence(files["HOST-EVIDENCE.json"], files[binary], revision, target), files


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--expect-sha256", required=True)
    parser.add_argument("--expect-revision", required=True)
    parser.add_argument("--expect-target", required=True)
    args = parser.parse_args()
    try:
        evidence, _ = verify(args.archive, args.expect_sha256, args.expect_revision,
                             args.expect_target)
    except (OSError, ValueError, RecursionError, RuntimeError, zipfile.BadZipFile) as error:
        parser.exit(1, f"external P01 host refused: {error}\n")
    print(canonical(dict(evidence, archive_sha256=args.expect_sha256, executed=False)).decode("ascii"),
          end="")


if __name__ == "__main__":
    main()
