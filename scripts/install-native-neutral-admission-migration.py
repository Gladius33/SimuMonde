#!/usr/bin/env python3
"""Inspect a neutral-admission migration kit against two independent pins."""

import argparse
from pathlib import Path
import json
import os
import re
import runpy
import stat
import sys
import tarfile
import tempfile

HERE = Path(__file__).resolve().parent


def inspect(archive, expected_sha, native_sha, target, admission_map):
    package = runpy.run_path(str(HERE / "package-native-neutral-admission-migration.py"))
    comparison = runpy.run_path(str(HERE / "verify-native-legacy-service-migration-bundle.py"))
    require, digest = package["require"], package["digest"]
    require(all(re.fullmatch(r"[a-f0-9]{64}", pin) for pin in (expected_sha, native_sha)),
            "independently obtained lowercase SHA-256 pins are required")
    raw = package["read_regular"](archive, package["MAX_ARCHIVE_BYTES"])
    require(digest(raw) == expected_sha, "archive did not match the independently expected SHA-256")
    layout = package["layout_for"](admission_map)
    profile = "map" if admission_map else "venue"
    logical_bin = package["MAP_BINARY"] if admission_map else package["BINARY"]
    files = comparison["validate_archive"](raw, package | {
        "LAYOUT": layout, "canonical_archive": lambda members: package["canonical_archive"](members, admission_map),
    })
    package["check_native"](files[logical_bin], target)
    require(digest(files[logical_bin]) == native_sha, "native binary pin did not match")
    files["SHA256SUMS"] = "".join(f"{digest(files[name])}  {name}\n" for name in sorted(files)).encode("ascii")
    report = {"schema": "simumonde-neutral-admission-recipient-v1", "profile": profile,
              "archive_sha256": expected_sha, "native_sha256": native_sha, "target": target,
              "members": len(files), "executed": False, "installed": False}
    return report, files, {name: layout.get(name, (0o644, 4096))[0] for name in files}


def install(destination, files, modes):
    if (os.geteuid() == 0 or os.getuid() != os.geteuid() or os.getgid() != os.getegid()
            or destination.name in ("", ".", "..")):
        raise ValueError("use an unprivileged user and a fresh named directory")
    publish = runpy.run_path(str(HERE / "install-native-headless.py"))["rename_noreplace"]
    parent = destination.parent.resolve(strict=True)
    fd = os.open(parent, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        info = os.fstat(fd)
        if info.st_uid != os.geteuid() or info.st_mode & (stat.S_IWGRP | stat.S_IWOTH):
            raise ValueError("install into an existing directory you own")
        anchored = Path("/proc/self/fd") / str(fd)
        with tempfile.TemporaryDirectory(prefix=".simumonde-admission-install-", dir=anchored) as temp:
            image = Path(temp) / "image"
            image.mkdir(mode=0o700)
            for name, raw in sorted(files.items()):
                path = image / name
                path.parent.mkdir(mode=0o700, exist_ok=True)
                with path.open("xb") as output:
                    output.write(raw)
                    os.fchmod(output.fileno(), modes[name])
            if not os.path.samestat(info, parent.stat(follow_symlinks=False)):
                raise ValueError("installation parent changed")
            stage_fd = os.open(temp, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
            try:
                publish(stage_fd, "image", fd, destination.name)
            finally:
                os.close(stage_fd)
    finally:
        os.close(fd)


def verify_installed(directory, files, modes):
    bounded = runpy.run_path(str(HERE / "package-native-legacy-service-migration.py"))["read_regular"]
    fd = os.open(directory, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        anchored = Path("/proc/self/fd") / str(fd)
        expected = {Path(name).parts[0] for name in files}
        if set(os.listdir(fd)) != expected:
            raise ValueError("unexpected installed top-level members")
        for group in sorted(expected):
            members = [name for name in files if Path(name).parts[0] == group]
            if group in files:
                verify_file(anchored / group, group, files, modes, bounded)
                continue
            group_fd = os.open(group, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=fd)
            try:
                inner = Path("/proc/self/fd") / str(group_fd)
                if set(os.listdir(group_fd)) != {Path(name).name for name in members}:
                    raise ValueError("unexpected installed group members")
                for name in members:
                    verify_file(inner / Path(name).name, name, files, modes, bounded)
                if (set(os.listdir(group_fd)) != {Path(name).name for name in members}
                        or not os.path.samestat(os.fstat(group_fd), (anchored / group).lstat())):
                    raise ValueError("installed group changed during readback")
            finally:
                os.close(group_fd)
        if set(os.listdir(fd)) != expected or not os.path.samestat(os.fstat(fd), directory.lstat()):
            raise ValueError("installed directory changed during readback")
    finally:
        os.close(fd)


def verify_file(path, name, files, modes, bounded):
    before = path.lstat()
    if not stat.S_ISREG(before.st_mode) or stat.S_IMODE(before.st_mode) != modes[name]:
        raise ValueError("unexpected installed file mode or type")
    after = bounded(path, len(files[name]))
    final = path.lstat()
    if (after != files[name] or not os.path.samestat(before, final)
            or final.st_mode != before.st_mode or final.st_mtime_ns != before.st_mtime_ns
            or final.st_ctime_ns != before.st_ctime_ns):
        raise ValueError("installed bytes changed or did not match")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--archive-sha256", required=True)
    parser.add_argument("--native-sha256", required=True)
    parser.add_argument("--target", required=True)
    parser.add_argument("--admission-map", action="store_true")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--install", type=Path, metavar="NEW_DIRECTORY")
    mode.add_argument("--verify-install", type=Path, metavar="EXISTING_DIRECTORY")
    args = parser.parse_args()
    try:
        report, files, modes = inspect(args.archive, args.archive_sha256, args.native_sha256,
                               args.target, args.admission_map)
        if args.install is not None:
            install(args.install, files, modes)
            report["installed"] = True
        if args.verify_install is not None:
            verify_installed(args.verify_install, files, modes)
            report["existing_install_verified"] = True
    except (OSError, ValueError, tarfile.TarError):
        parser.exit(2, "neutral admission recipient verification refused\n")
    print(json.dumps(report, sort_keys=True))


if __name__ == "__main__":
    main()
