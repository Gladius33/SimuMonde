#!/usr/bin/env python3
"""Verify and install one scoped SimuMonde headless archive, without running it."""

import argparse
import ctypes
import errno
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import runpy
import stat
import sys
import tarfile
import tempfile

HERE = Path(__file__).resolve().parent
TARGET = "x86_64-unknown-linux-gnu"
PROFILES = ("core", "gameplay", "social", "paired")
RENAME_NOREPLACE = 1


def rename_noreplace(source_dir, source, destination_dir, destination):
    """Atomic directory publication, with no replacing fallback."""
    try:
        rename = ctypes.CDLL(None, use_errno=True).renameat2
    except AttributeError as error:
        raise OSError("the Linux runtime must provide renameat2(RENAME_NOREPLACE)") from error
    rename.argtypes = [ctypes.c_int, ctypes.c_char_p, ctypes.c_int, ctypes.c_char_p, ctypes.c_uint]
    rename.restype = ctypes.c_int
    if rename(source_dir, os.fsencode(source), destination_dir, os.fsencode(destination),
              RENAME_NOREPLACE) != 0:
        code = ctypes.get_errno()
        raise OSError(code, os.strerror(code), destination)


def read_snapshot(source, destination, maximum, read_regular):
    """Capture bounded bytes before inspection; no source is ever opened for writing."""
    stream, size = read_regular(source, maximum)
    with stream:
        raw = stream.read(size + 1)
    if len(raw) != size:
        raise ValueError(f"source size changed while reading: {source.name}")
    with destination.open("xb") as target:
        target.write(raw)


def write_members(archive, image, report, selection):
    binary_name = f"bin/{selection.executable}"
    trusted_names = {"QUICKSTART.md", "SHA256SUMS", binary_name, selection.sample}
    members = report["members"]
    if {member["name"] for member in members} != trusted_names or len(members) != len(trusted_names):
        raise ValueError("unapproved member set in inspected archive")
    image.mkdir(mode=0o700)
    # Only the inspector's small canonical allowlist determines output paths.
    # tarfile is used to read bytes, never to extract paths, metadata or links.
    with tarfile.open(archive, "r:") as package:
        for member in members:
            name, size = member["name"], member["bytes"]
            entry = package.getmember(name)
            if not entry.isreg() or entry.size != size:
                raise ValueError(f"verified member changed before staging: {name}")
            source = package.extractfile(entry)
            if source is None:
                raise ValueError(f"missing inspected member: {name}")
            with source:
                data = source.read(size + 1)
            if len(data) != size or hashlib.sha256(data).hexdigest() != member["sha256"]:
                raise ValueError(f"verified member changed before staging: {name}")
            path = image / name
            path.parent.mkdir(mode=0o700, exist_ok=True)
            with path.open("xb") as output:
                output.write(data)
                output.flush()
                os.fchmod(output.fileno(), 0o755 if name == binary_name else 0o644)
                os.fsync(output.fileno())


def install(archive, destination, profile, expected_sha=None):
    if sys.platform != "linux" or platform.machine() != "x86_64":
        raise ValueError("installation is supported only on Linux x86_64")
    if os.geteuid() == 0:
        raise ValueError("use an unprivileged user, not root")
    if os.getuid() != os.geteuid() or os.getgid() != os.getegid():
        raise ValueError("do not run this installer with changed process credentials")
    if profile not in PROFILES:
        raise ValueError("unsupported install profile")
    if expected_sha is not None and not re.fullmatch(r"[a-f0-9]{64}", expected_sha):
        raise ValueError("expected SHA-256 must be exactly 64 lowercase hex characters")
    if destination.name in ("", ".", ".."):
        raise ValueError("choose a fresh named installation directory")

    # This file is trusted repository code, not an installer supplied by the
    # archive. Capturing the three inputs first avoids treating a second read
    # of the untrusted source pathname as identical to the inspected bytes.
    inspector = runpy.run_path(str(HERE / "export-native-headless.py"))
    found, selection, target = inspector["identification"](archive.name)
    if target != TARGET:
        raise ValueError(f"archive target {target} cannot be installed; expected {TARGET}")
    if found != profile:
        raise ValueError(f"expected profile {profile}, found {found}")

    parent = destination.parent.resolve(strict=True)
    name = destination.name
    parent_fd = os.open(parent, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        metadata = os.fstat(parent_fd)
        if metadata.st_uid != os.geteuid() or metadata.st_mode & (stat.S_IWGRP | stat.S_IWOTH):
            raise ValueError("destination parent must be an existing private directory you own")
        try:
            os.stat(name, dir_fd=parent_fd, follow_symlinks=False)
        except FileNotFoundError:
            pass
        else:
            raise FileExistsError(errno.EEXIST, "installation destination already exists", name)

        # Anchor staging to the directory we opened. If an ancestor is
        # renamed, pathname reuse cannot redirect the private work or rename.
        anchored = Path("/proc/self/fd") / str(parent_fd)
        with tempfile.TemporaryDirectory(prefix=".simumonde-install-", dir=anchored) as temp:
            stage = Path(temp)
            stage_fd = os.open(stage, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
            try:
                input_archive = stage / archive.name
                checksum = archive.with_suffix(".tar.sha256")
                provenance = inspector["provenance_path"](archive)
                read_regular = inspector["regular_read"]
                for source, copied, limit in (
                    (archive, input_archive, inspector["ARCHIVE_LIMIT"]),
                    (checksum, stage / checksum.name, 192),
                    (provenance, stage / provenance.name, inspector["REPORT_LIMIT"]),
                ):
                    read_snapshot(source, copied, limit, read_regular)
                report = inspector["inspect"](input_archive, profile)
                inspector["verify_provenance"](input_archive, report)
                if expected_sha is not None and report["sha256"] != expected_sha:
                    raise ValueError("inspected archive differs from the independently expected SHA-256")
                write_members(input_archive, stage / "image", report, selection)
                current_parent = os.stat(parent, follow_symlinks=False)
                if (current_parent.st_dev, current_parent.st_ino) != (metadata.st_dev, metadata.st_ino):
                    raise ValueError("destination parent changed during installation")
                # Must fail if a symlink, file or directory appeared after
                # the preflight. There is deliberately no plain rename.
                rename_noreplace(stage_fd, "image", parent_fd, name)
            finally:
                os.close(stage_fd)
    finally:
        os.close(parent_fd)
    return {
        "profile": profile, "target": target, "sha256": report["sha256"],
        "directory": str(parent / name), "executable": f"bin/{selection.executable}",
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--expect", choices=PROFILES, required=True)
    parser.add_argument("--destination", type=Path, required=True)
    parser.add_argument("--expect-sha256", help="optional SHA-256 obtained independently")
    args = parser.parse_args()
    try:
        report = install(args.archive, args.destination, args.expect, args.expect_sha256)
    except (OSError, ValueError, tarfile.TarError) as error:
        parser.exit(1, f"headless install failed: {error}\n")
    print(json.dumps(report, sort_keys=True))


if __name__ == "__main__":
    main()
