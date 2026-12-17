#!/usr/bin/env python3
"""Verify a portable neutral core pair on the recipient without executing it."""
import argparse
import hashlib
import io
from itertools import islice
import json
from pathlib import Path
import re
import runpy
import stat
import sys
import tarfile

HERE = Path(__file__).resolve().parent
RECEIPT_LIMIT = 8192
SDK_LIMIT = 2 * 1024 * 1024
SDK_NAME = re.compile(r"simumonde-core-sdk-[0-9A-Za-z.+-]+\.tar")
SHA256 = re.compile(r"[0-9a-f]{64}")
REVISION = re.compile(r"(?:[a-f0-9]{40}|[a-f0-9]{64})")

# This is the complete closure for static receipt verification, not the
# installation or exporter. Obtain the files from the trusted source.
RECIPIENT_FILES = (
    "verify-portable-core-candidate.py",
    "verify-native-core-scenario-bundle.py",
    "install-native-core-scenario.py",
    "build-portable-core-candidate.py",
    "package-native-core-sdk.py",
    "package-native-core-scenario.py",
    "package-native-clock.py",
    "export-native-headless.py",
)


def require(ok, message):
    if not ok:
        raise ValueError(message)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def verify(directory, revision, target, receipt_pin):
    require(REVISION.fullmatch(revision), "expected complete trusted Git revision")
    require(SHA256.fullmatch(receipt_pin), "expected independent lowercase receipt SHA-256")
    require(all((HERE / name).is_file() for name in RECIPIENT_FILES),
            "trusted static verifier is incomplete; see the recipient tool list")
    bundle = runpy.run_path(str(HERE / "verify-native-core-scenario-bundle.py"))
    bundle["native_target"](target)
    meta = directory.lstat()
    require(stat.S_ISDIR(meta.st_mode) and not getattr(meta, "st_file_attributes", 0) & 0x400,
            "candidate must be a local directory, not a link or reparse point")
    installer = runpy.run_path(str(HERE / "install-native-core-scenario.py"))
    builder = runpy.run_path(str(HERE / "build-portable-core-candidate.py"))
    regular = installer["regular_bytes"]
    canonical = builder["canonical"]
    entries = {path.name for path in islice(directory.iterdir(), 6)}
    runtime = f"simumonde-native-core-scenario-{target}.tar"
    sdk_names = {name for name in entries if SDK_NAME.fullmatch(name)}
    require(len(sdk_names) == 1, "candidate must have exactly one source SDK")
    sdk = sdk_names.pop()
    require(entries == {"candidate.json", runtime, runtime + ".sha256", sdk, sdk + ".sha256"},
            "candidate file set does not match the runtime plus source SDK pair")
    raw = regular(directory / "candidate.json", RECEIPT_LIMIT)
    require(digest(raw) == receipt_pin, "candidate receipt differs from the independent pin")
    try:
        record = json.loads(raw)
    except RecursionError as error:
        raise ValueError("candidate receipt nesting is invalid") from error
    require(isinstance(record, dict) and set(record) == {
        "schema", "revision", "target", "compiler", "runtime_sha256", "sdk_sha256",
        "binary_sha256", "rebuilt_byte_exact", "installed_smoke", "publication_status",
    }, "candidate receipt fields do not match its contract")
    require(canonical(record) == raw, "candidate receipt is not canonical")
    require(record["schema"] == builder["SCHEMA"]
            and record["revision"] == revision and record["target"] == target
            and record["rebuilt_byte_exact"] is True
            and record["publication_status"] == "not-authorized-by-this-record"
            and canonical(record["installed_smoke"]) == canonical(builder["SMOKE"])
            and isinstance(record["compiler"], str)
            and re.fullmatch(r"rustc [A-Za-z0-9 .()+_-]{1,160}", record["compiler"]),
            "candidate receipt targets another contract, revision or system")

    def capture(name, pin, maximum):
        require(isinstance(pin, str) and SHA256.fullmatch(pin), "invalid archive SHA-256 in receipt")
        require(regular(directory / (name + ".sha256"), 192)
                == f"{pin}  {name}\n".encode("ascii"), "candidate checksum sidecar differs")
        data = regular(directory / name, maximum)
        require(digest(data) == pin, "candidate archive differs from the pinned receipt")
        return data

    runtime_data = capture(runtime, record["runtime_sha256"], installer["LIMIT"])
    sdk_data = capture(sdk, record["sdk_sha256"], SDK_LIMIT)
    source_packager = runpy.run_path(str(HERE / "package-native-core-sdk.py"))
    sdk_count = source_packager["inspect_received"](sdk_data, sdk, revision)
    package = runpy.run_path(str(HERE / "package-native-core-scenario.py"))
    binary = f"bin/{package['executable_name'](target)}"
    members, _ = installer["verify_archive_bytes"](runtime_data, binary)
    require(digest(members[binary]) == record["binary_sha256"], "runtime binary digest differs")
    bundle["verify_executable_header"](io.BytesIO(members[binary]), target)
    return {
        "status": "verified_core_candidate_bytes",
        "revision": revision, "target": target, "receipt_sha256": receipt_pin,
        "runtime_sha256": record["runtime_sha256"], "sdk_sha256": record["sdk_sha256"],
        "binary_sha256": record["binary_sha256"],
        "sdk_members_checked": sdk_count,
        "runtime_executed": False, "sdk_built": False, "publication_authorized": False,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--expect-revision", required=True)
    parser.add_argument("--expect-target", required=True)
    parser.add_argument("--receipt-sha256", required=True)
    args = parser.parse_args()
    try:
        receipt = verify(args.directory, args.expect_revision, args.expect_target, args.receipt_sha256)
    except (OSError, ValueError, KeyError, TypeError, RecursionError, tarfile.TarError) as error:
        print(f"candidate verification refused: {error}", file=sys.stderr)
        return 2
    print(json.dumps(receipt, sort_keys=True))
    return 0


if __name__ == "__main__":
    sys.exit(main())
