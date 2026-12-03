#!/usr/bin/env python3
"""Install, verify, or plan removal of one scoped headless bundle without running it."""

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
PLAN_ENTRIES_LIMIT = 64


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



def installed_signature(info):
    return (info.st_dev, info.st_ino, info.st_mode, info.st_uid, info.st_gid, info.st_nlink,
            info.st_size, info.st_mtime_ns, info.st_ctime_ns)


def open_prefix(path):
    if path.name in ("", ".", "..") or ".." in path.parts:
        raise ValueError("use a named installed prefix without parent traversal")
    flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
    absolute = path.absolute()
    parent = os.open(absolute.anchor, flags)
    try:
        for index, name in enumerate(absolute.parts[1:]):
            mode = flags if index + 2 < len(absolute.parts) else flags | os.O_NOATIME
            child = os.open(name, mode, dir_fd=parent)
            os.close(parent)
            parent = child
        result, parent = parent, None
        return result
    finally:
        if parent is not None:
            os.close(parent)


def list_installed(directory, names):
    seen = set()
    with os.scandir(directory) as entries:
        for entry in entries:
            if entry.name not in names or entry.name in seen:
                raise ValueError(f"unexpected entry in installed prefix: {entry.name!r}")
            seen.add(entry.name)
    if seen != set(names):
        raise ValueError(f"missing installed entries: {', '.join(sorted(set(names) - seen))}")


def verify_installed_file(directory, name, member, mode, before):
    # Pin a path descriptor first, which cannot trigger side effects from
    # a device or FIFO substituted for the expected regular file.
    pin = os.open(name, os.O_PATH | os.O_NOFOLLOW, dir_fd=directory)
    try:
        info = os.fstat(pin)
        if (installed_signature(info) != installed_signature(before)
                or not stat.S_ISREG(info.st_mode) or info.st_nlink != 1
                or stat.S_IMODE(info.st_mode) != mode or info.st_size != member["bytes"]):
            raise ValueError(f"wrong installed type, mode, link count or size: {member['name']}")
        descriptor = os.open(f"/proc/self/fd/{pin}", os.O_RDONLY | os.O_NONBLOCK | os.O_NOATIME)
        with os.fdopen(descriptor, "rb") as source:
            digest = hashlib.sha256()
            remaining = member["bytes"]
            while remaining:
                chunk = source.read(min(128 * 1024, remaining))
                if not chunk:
                    raise ValueError(f"installed member truncated: {member['name']}")
                remaining -= len(chunk)
                digest.update(chunk)
            if (source.read(1) or digest.hexdigest() != member["sha256"]
                    or installed_signature(os.fstat(source.fileno())) != installed_signature(info)):
                raise ValueError(f"installed member differs from the verified archive: {member['name']}")
    finally:
        os.close(pin)


def verify_installed_tree(directory, expected, binary, device):
    initial = os.fstat(directory)
    if (initial.st_dev != device or initial.st_uid != os.geteuid()
            or stat.S_IMODE(initial.st_mode) != 0o700):
        raise ValueError("installed directories must have their original private mode and owner")
    list_installed(directory, expected)
    observed = {}
    for name, child in expected.items():
        before = os.stat(name, dir_fd=directory, follow_symlinks=False)
        if before.st_dev != device or before.st_uid != os.geteuid():
            raise ValueError(f"unexpected installed owner or device: {name}")
        observed[name] = installed_signature(before)
        if isinstance(child, dict) and "name" not in child:
            flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_NOATIME
            child_fd = os.open(name, flags, dir_fd=directory)
            try:
                if installed_signature(os.fstat(child_fd)) != observed[name]:
                    raise ValueError(f"installed directory changed during verification: {name}")
                verify_installed_tree(child_fd, child, binary, device)
            finally:
                os.close(child_fd)
        else:
            verify_installed_file(directory, name, child,
                                  0o755 if child["name"] == binary else 0o644, before)
    list_installed(directory, expected)
    for name, signature in observed.items():
        if installed_signature(os.stat(name, dir_fd=directory, follow_symlinks=False)) != signature:
            raise ValueError(f"installed entry changed during verification: {name}")
    if installed_signature(os.fstat(directory)) != installed_signature(initial):
        raise ValueError("installed directory changed during verification")


def pinned_installation_reference(archive, profile, expected_sha, expected_provenance):
    if profile not in PROFILES:
        raise ValueError("unsupported installed profile")
    if sys.platform != "linux" or platform.machine() != "x86_64":
        raise ValueError("installed verification is supported only on Linux x86_64")
    if os.geteuid() == 0 or os.getuid() != os.geteuid() or os.getgid() != os.getegid():
        raise ValueError("verify with the ordinary unprivileged user who installed the bundle")
    if not expected_sha or not re.fullmatch(r"[a-f0-9]{64}", expected_sha):
        raise ValueError("installed verification requires an independently expected archive SHA-256")
    if expected_provenance is not None and not re.fullmatch(r"[a-f0-9]{64}", expected_provenance):
        raise ValueError("expected provenance SHA-256 must be exactly 64 lowercase hex characters")
    inspector = runpy.run_path(str(HERE / "export-native-headless.py"))
    found, selection, target = inspector["identification"](archive.name)
    if found != profile or target != TARGET:
        raise ValueError(f"expected profile {profile} and target {TARGET}, found {found} and {target}")
    report = inspector["inspect"](archive, profile)
    if report["sha256"] != expected_sha:
        raise ValueError("inspected archive differs from the independently expected SHA-256")
    provenance = inspector["verify_provenance"](archive, report)
    provenance_sha = hashlib.sha256(inspector["encode_provenance"](provenance)).hexdigest()
    if expected_provenance is not None and provenance_sha != expected_provenance:
        raise ValueError("archive provenance differs from the independently expected SHA-256")

    # The canonical inspector has already enforced a fixed, trusted member
    # list. This second allowlist is shared with the installer's supported shape.
    binary = f"bin/{selection.executable}"
    approved = {"QUICKSTART.md", "SHA256SUMS", binary, selection.sample}
    members = report["members"]
    if {member["name"] for member in members} != approved or len(members) != len(approved):
        raise ValueError("unapproved member set in inspected archive")
    tree = {}
    for member in members:
        branch = tree
        *parents, name = member["name"].split("/")
        for parent in parents:
            branch = branch.setdefault(parent, {})
        branch[name] = member

    return report, provenance, provenance_sha, binary, tree


def verify_installed(archive, prefix, profile, expected_sha, expected_provenance=None):
    report, provenance, provenance_sha, binary, tree = pinned_installation_reference(
        archive, profile, expected_sha, expected_provenance,
    )
    fd = open_prefix(prefix)
    try:
        initial = os.fstat(fd)
        verify_installed_tree(fd, tree, binary, initial.st_dev)
        again = open_prefix(prefix)
        try:
            if installed_signature(os.fstat(again)) != installed_signature(initial):
                raise ValueError("installed prefix pathname changed during verification")
        finally:
            os.close(again)
    finally:
        os.close(fd)
    return {
        "verified": True, "profile": profile, "target": report["target"], "sha256": report["sha256"],
        "provenance_sha256": provenance_sha, "source": provenance.get("source"),
        "directory": str(prefix.absolute()), "executable": binary, "members": report["members"],
    }


def planning_snapshot(directory):
    signatures = {}
    with os.scandir(directory) as entries:
        for entry in entries:
            if len(signatures) >= PLAN_ENTRIES_LIMIT:
                raise ValueError("installed directory exceeds the uninstall inventory bound")
            signatures[entry.name] = os.stat(
                entry.name, dir_fd=directory, follow_symlinks=False,
            )
    return signatures


def plan_installed_entries(directory, expected, binary, device, parts, findings):
    initial = os.fstat(directory)
    observed = planning_snapshot(directory)
    for name in sorted(set(observed) | set(expected)):
        relative = "/".join((*parts, name))
        child = expected.get(name)
        info = observed.get(name)
        if child is None:
            findings["preserve"].append({"path": relative, "reason": "not-in-bundle"})
        elif info is None:
            findings["missing"].append({"path": relative})
        elif info.st_dev != device or info.st_uid != os.geteuid():
            findings["preserve"].append({"path": relative, "reason": "different-owner-or-device"})
        elif "name" not in child:
            if not stat.S_ISDIR(info.st_mode) or stat.S_IMODE(info.st_mode) != 0o700:
                findings["preserve"].append({"path": relative, "reason": "untrusted-directory"})
                continue
            flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_NOATIME
            fd = os.open(name, flags, dir_fd=directory)
            try:
                if installed_signature(os.fstat(fd)) != installed_signature(info):
                    raise ValueError("installed directory changed during planning")
                plan_installed_entries(fd, child, binary, device, (*parts, name), findings)
            finally:
                os.close(fd)
        else:
            mode = 0o755 if child["name"] == binary else 0o644
            try:
                verify_installed_file(directory, name, child, mode, info)
            except (OSError, ValueError):
                findings["preserve"].append({"path": relative, "reason": "unverified-installed-file"})
            else:
                findings["file_candidates"].append({
                    "path": relative, "bytes": child["bytes"], "sha256": child["sha256"],
                })

    after = planning_snapshot(directory)
    if (after.keys() != observed.keys() or any(
        installed_signature(after[name]) != installed_signature(info)
        for name, info in observed.items()
    ) or installed_signature(os.fstat(directory)) != installed_signature(initial)):
        raise ValueError("installed directory changed during planning")


def plan_uninstall(archive, prefix, profile, expected_sha, expected_provenance=None):
    report, _, provenance_sha, binary, tree = pinned_installation_reference(
        archive, profile, expected_sha, expected_provenance,
    )
    findings = {"file_candidates": [], "preserve": [], "missing": []}
    fd = open_prefix(prefix)
    try:
        initial = os.fstat(fd)
        if initial.st_uid != os.geteuid() or stat.S_IMODE(initial.st_mode) != 0o700:
            raise ValueError("installed prefix must have its original private mode and owner")
        plan_installed_entries(fd, tree, binary, initial.st_dev, (), findings)
        again = open_prefix(prefix)
        try:
            if installed_signature(os.fstat(again)) != installed_signature(initial):
                raise ValueError("installed prefix pathname changed during planning")
        finally:
            os.close(again)
    finally:
        os.close(fd)
    for rows in findings.values():
        rows.sort(key=lambda row: row["path"])
    return {
        "format": "simumonde-headless-uninstall-plan-v1", "profile": profile,
        "target": report["target"], "directory": str(prefix.absolute()),
        "sha256": report["sha256"], "provenance_sha256": provenance_sha,
        "removed": 0, **findings,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--expect", choices=PROFILES, required=True)
    action = parser.add_mutually_exclusive_group(required=True)
    action.add_argument("--destination", type=Path, help="install to a fresh directory")
    action.add_argument("--verify-installed", type=Path, metavar="PREFIX",
                        help="read-only check of an installed prefix against a pinned archive")
    action.add_argument("--plan-uninstall", type=Path, metavar="PREFIX",
                        help="read-only inventory of bundle files and local changes, never removes files")
    parser.add_argument("--expect-sha256", help="archive SHA-256 obtained independently")
    parser.add_argument("--expect-provenance-sha256",
                        help="optional independent pin for the provenance report, verification or planning")
    args = parser.parse_args()
    if args.destination is not None and args.expect_provenance_sha256 is not None:
        parser.error("--expect-provenance-sha256 requires --verify-installed or --plan-uninstall")
    try:
        if args.plan_uninstall is not None:
            report = plan_uninstall(args.archive, args.plan_uninstall, args.expect,
                                    args.expect_sha256, args.expect_provenance_sha256)
        elif args.verify_installed is not None:
            report = verify_installed(args.archive, args.verify_installed, args.expect,
                                      args.expect_sha256, args.expect_provenance_sha256)
        else:
            report = install(args.archive, args.destination, args.expect, args.expect_sha256)
    except (OSError, ValueError, tarfile.TarError) as error:
        failure = ("uninstall planning" if args.plan_uninstall is not None
                   else "installed verification" if args.verify_installed is not None
                   else "install")
        parser.exit(1, f"headless {failure} failed: {error}\n")
    print(json.dumps(report, sort_keys=True))


if __name__ == "__main__":
    main()
