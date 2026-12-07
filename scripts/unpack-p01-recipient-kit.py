#!/usr/bin/env python3
"""Verify and unpack an externally hash-pinned P01 kit, without execution."""

import argparse
import hashlib
import hmac
import io
import json
import os
from pathlib import Path
import platform
import re
import stat
import zipfile


MAX_KIT = 33 * 1024 * 1024
MEMBERS = {
    "INSTALL.txt": 16 * 1024,
    "KIT.json": 8 * 1024,
    "install-p01-runtime.py": 128 * 1024,
    "runtime.tar": 32 * 1024 * 1024,
}
DIGESTS = {
    "INSTALL.txt": "instructions_sha256",
    "install-p01-runtime.py": "installer_sha256",
    "runtime.tar": "runtime_sha256",
}
SCHEMA = "simumonde-p01-recipient-kit-v1"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def native_target():
    suffix = {
        "Linux": "unknown-linux-gnu",
        "Darwin": "apple-darwin",
        "Windows": "pc-windows-msvc",
    }.get(platform.system())
    machine = platform.machine().lower()
    machine = {"amd64": "x86_64", "arm64": "aarch64"}.get(machine, machine)
    require(suffix is not None and machine in {"x86_64", "aarch64"}, "unsupported native platform")
    return f"{machine}-{suffix}"


def read_bounded(path):
    require(stat.S_ISREG(path.lstat().st_mode), "kit must be a regular file")
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0)
    flags |= getattr(os, "O_BINARY", 0)
    with os.fdopen(os.open(path, flags), "rb") as source:
        observed = os.fstat(source.fileno())
        require(stat.S_ISREG(observed.st_mode) and 0 < observed.st_size <= MAX_KIT,
                "kit is empty, oversized, or not regular")
        raw = source.read(MAX_KIT + 1)
    require(len(raw) == observed.st_size, "kit size changed while reading")
    return raw


def canonical_zip(files):
    stream = io.BytesIO()
    with zipfile.ZipFile(stream, "w", compression=zipfile.ZIP_STORED, allowZip64=False) as archive:
        for name in MEMBERS:
            info = zipfile.ZipInfo(name, (1980, 1, 1, 0, 0, 0))
            info.create_system = 3
            info.create_version = info.extract_version = 20
            info.external_attr = 0o100644 << 16
            archive.writestr(info, files[name])
    return stream.getvalue()


def verify_kit(path, expected_sha256, expected_revision, *, inventory_target=None):
    require(re.fullmatch(r"[0-9a-f]{64}", expected_sha256), "expected SHA-256 must be lowercase hex")
    require(re.fullmatch(r"[0-9a-f]{40}|[0-9a-f]{64}", expected_revision),
            "expected Git revision must be full lowercase hex")
    raw = read_bounded(Path(path))
    require(hmac.compare_digest(digest(raw), expected_sha256), "kit SHA-256 mismatch")
    try:
        with zipfile.ZipFile(io.BytesIO(raw)) as archive:
            infos = archive.infolist()
            require(not archive.comment and [i.filename for i in infos] == list(MEMBERS),
                    "kit member set/order mismatch")
            for i in infos:
                require(
                    i.orig_filename == i.filename and i.compress_type == zipfile.ZIP_STORED
                    and i.compress_size == i.file_size and 0 < i.file_size <= MEMBERS[i.filename]
                    and i.date_time == (1980, 1, 1, 0, 0, 0) and i.create_system == 3
                    and i.create_version == i.extract_version == 20
                    and i.external_attr == 0o100644 << 16
                    and i.internal_attr == i.flag_bits == 0 and not i.extra and not i.comment,
                    "invalid ZIP member metadata",
                )
            files = {i.filename: archive.read(i) for i in infos}
    except (zipfile.BadZipFile, UnicodeError, NotImplementedError) as error:
        raise ValueError("invalid kit ZIP") from error
    require(canonical_zip(files) == raw, "noncanonical ZIP layout")
    manifest = json.loads(files["KIT.json"].decode("ascii"))
    require(isinstance(manifest, dict) and set(manifest) == {"schema", "revision", "target", *DIGESTS.values()},
            "invalid KIT.json fields")
    canonical = (json.dumps(manifest, sort_keys=True, separators=(",", ":")) + "\n").encode("ascii")
    require(canonical == files["KIT.json"], "noncanonical KIT.json")
    require(manifest["schema"] == SCHEMA and manifest["revision"] == expected_revision,
            "kit schema or revision mismatch")
    target = native_target() if inventory_target is None else inventory_target
    require(target in {f"{cpu}-{system}" for cpu in ("x86_64", "aarch64")
                       for system in ("unknown-linux-gnu", "apple-darwin", "pc-windows-msvc")},
            "unsupported inventory target")
    require(manifest["target"] == target, "kit does not target this native machine or requested inventory target")
    require(files["INSTALL.txt"].isascii(), "instructions must be ASCII")
    for name, field in DIGESTS.items():
        require(manifest[field] == digest(files[name]), f"kit member digest mismatch: {name}")
    return manifest, files


def write_members(directory, files):
    """Write verified files in a new directory under a controlled parent."""
    directory = Path(directory)
    require(set(files) == set(MEMBERS), "invalid write set")
    directory.mkdir(mode=0o700)
    created = []
    try:
        for name in MEMBERS:
            target = directory / name
            with target.open("xb") as output:
                created.append(target)
                output.write(files[name])
    except BaseException:
        for target in reversed(created):
            target.unlink(missing_ok=True)
        try:
            directory.rmdir()
        except OSError:
            pass  # refuse to remove entries we did not create
        raise


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("kit", type=Path)
    parser.add_argument("--expect-sha256", required=True)
    parser.add_argument("--expect-revision", required=True)
    parser.add_argument("--unpack-dir", type=Path, required=True)
    args = parser.parse_args()
    try:
        manifest, files = verify_kit(args.kit, args.expect_sha256, args.expect_revision)
        write_members(args.unpack_dir, files)
    except (OSError, ValueError) as error:
        parser.exit(1, f"P01 kit rejected: {error}\n")
    print(json.dumps(manifest | {
        "kit_sha256": args.expect_sha256, "unpacked": True,
    }, sort_keys=True))


if __name__ == "__main__":
    main()
