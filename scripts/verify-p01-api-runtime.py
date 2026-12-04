#!/usr/bin/env python3
"""Verify a trusted local synthetic API candidate before any installation or execution."""
import argparse
import hmac
import importlib.util
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tarfile

sys.dont_write_bytecode = True
_spec = importlib.util.spec_from_file_location(
    "_p01_api_packager", Path(__file__).with_name("package-p01-api-runtime.py")
)
PACKAGE = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(PACKAGE)
FORMAT = PACKAGE.FORMAT
require = PACKAGE.require


def version(raw):
    require(isinstance(raw, str) and re.fullmatch(r"[0-9]{1,5}(?:\.[0-9]{1,5}){1,3}", raw),
            "invalid GNU libc version")
    parts = tuple(int(part) for part in raw.split("."))
    return parts + (0,) * (4 - len(parts))


def host_libc():
    require(FORMAT.native()[0] == PACKAGE.TARGET, "this candidate targets Linux x86-64 GNU only")
    label = os.confstr("CS_GNU_LIBC_VERSION")
    require(isinstance(label, str) and label.startswith("glibc "),
            "the installed host must expose a GNU libc version")
    return label[6:]


def verify_files(files, revision, libc):
    parsed = json.loads(files["RUNTIME.json"].decode("ascii"))
    require(isinstance(parsed, dict), "manifest is not a typed record")
    compiler = parsed.get("compiler")
    require(isinstance(compiler, str) and re.fullmatch(
                r"rustc [0-9]+\.[0-9]+\.[0-9]+ \([a-f0-9]+ [0-9-]+\)", compiler),
            "invalid compiler provenance")
    floor = parsed.get("gnu_libc_symbol_floor")
    require(version(libc) >= version(floor), "installed GNU libc predates the required symbol floor")
    expected, canonical = PACKAGE.runtime_files(revision, compiler, floor, files[PACKAGE.PROGRAM])
    require(files == canonical, "candidate manifest or checksums do not match its trusted identity")
    return expected


def verified_archive(archive, sha, revision, libc):
    raw = FORMAT.read_regular(archive, FORMAT.LIMIT)
    require(hmac.compare_digest(FORMAT.sha256(raw), sha), "archive does not match the trusted digest")
    files = FORMAT.archive_members(raw, PACKAGE.PROGRAM)
    require(raw == FORMAT.canonical_archive(files, PACKAGE.PROGRAM),
            "candidate archive is not the expected canonical USTAR")
    return verify_files(files, revision, libc), files


def add_trust_arguments(parser):
    parser.add_argument("--expect-sha256", required=True, help="known trusted SHA-256, not an adjacent sidecar")
    parser.add_argument("--expect-revision", required=True, help="known source revision")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    add_trust_arguments(parser)
    args = parser.parse_args()
    try:
        require(re.fullmatch(r"[a-f0-9]{64}", args.expect_sha256), "expected a lowercase archive SHA-256")
        PACKAGE.validate_revision(args.expect_revision)
        libc = host_libc()
        result, _ = verified_archive(args.archive, args.expect_sha256, args.expect_revision, libc)
    except (OSError, ValueError, KeyError, TypeError, tarfile.TarError, subprocess.SubprocessError) as error:
        parser.exit(1, f"local API candidate refused: {error}\n")
    print(json.dumps(result | {"archive_sha256": args.expect_sha256, "host_gnu_libc": libc,
                               "executed": False, "installed": False}, sort_keys=True))


if __name__ == "__main__":
    main()
