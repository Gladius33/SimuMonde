#!/usr/bin/env python3
"""Install one independently pinned navigation kit without running its contents."""
import argparse
import errno
import json
import os
from pathlib import Path
import re
import runpy
import stat
import sys
import tarfile
import tempfile

HERE = Path(__file__).resolve().parent


def install(archive, destination, archive_sha256, target):
    if sys.platform != "linux" or os.geteuid() == 0:
        raise ValueError("use an unprivileged Linux account")
    if os.getuid() != os.geteuid() or os.getgid() != os.getegid():
        raise ValueError("changed process credentials are not supported")
    if (re.fullmatch(r"[a-f0-9]{64}", archive_sha256) is None
            or re.fullmatch(r"(x86_64|aarch64)-unknown-linux-(gnu|musl)", target) is None):
        raise ValueError("expected an independent archive SHA-256 and exact Linux target")
    if destination.name in {"", ".", ".."}:
        raise ValueError("choose a fresh named installation directory")
    tools = runpy.run_path(str(HERE / "package-native-historical-navigation.py"))
    compare = runpy.run_path(str(HERE / "verify-native-legacy-service-migration-bundle.py"))
    publish = runpy.run_path(str(HERE / "install-native-headless.py"))["rename_noreplace"]
    if archive.name != f"{tools['PROFILE']}-{target}.tar":
        raise ValueError("unexpected archive filename")
    bounded, digest = tools["read_regular"], tools["digest"]
    raw = bounded(archive, tools["SHARED"]["MAX_ARCHIVE_BYTES"])
    if digest(raw) != archive_sha256:
        raise ValueError("archive does not match the independent SHA-256")
    manifest = f"{archive_sha256}  {archive.name}\n".encode("ascii")
    if bounded(archive.with_suffix(".tar.sha256"), 192) != manifest:
        raise ValueError("sidecar does not match the pinned archive")
    files = compare["validate_archive"](raw, tools)
    binary = tools["BINARY"]
    tools["check_native"](files[binary], target)

    def sync_directory(path):
        fd = os.open(path, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
        try:
            os.fsync(fd)
        finally:
            os.close(fd)

    parent = destination.parent.resolve(strict=True)
    name = destination.name
    parent_fd = os.open(parent, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        meta = os.fstat(parent_fd)
        if meta.st_uid != os.geteuid() or meta.st_mode & (stat.S_IWGRP | stat.S_IWOTH):
            raise ValueError("destination parent must be an existing private directory you own")
        try:
            os.stat(name, dir_fd=parent_fd, follow_symlinks=False)
        except FileNotFoundError:
            pass
        else:
            raise FileExistsError(errno.EEXIST, "installation destination already exists", name)
        anchored = Path("/proc/self/fd") / str(parent_fd)
        with tempfile.TemporaryDirectory(prefix=".simumonde-navigation-install-", dir=anchored) as temp:
            stage = Path(temp)
            image = stage / "image"
            image.mkdir(mode=0o700)
            internal = "".join(f"{digest(files[item])}  {item}\n" for item in sorted(files)).encode("ascii")
            directories = {image}
            # Only canonical, allowlisted paths are written. No tar metadata or
            # links are applied, and no archived executable or script is run.
            for member, payload in (files | {"SHA256SUMS": internal}).items():
                leaf = image / member
                leaf.parent.mkdir(mode=0o700, exist_ok=True)
                directories.add(leaf.parent)
                with leaf.open("xb") as stream:
                    stream.write(payload)
                    stream.flush()
                    os.fchmod(stream.fileno(), tools["LAYOUT"].get(member, (0o644, 4096))[0])
                    os.fsync(stream.fileno())
            for directory in sorted(directories, key=lambda p: len(p.parts), reverse=True):
                sync_directory(directory)
            stage_fd = os.open(stage, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
            try:
                current = os.stat(parent, follow_symlinks=False)
                if (current.st_dev, current.st_ino) != (meta.st_dev, meta.st_ino):
                    raise ValueError("destination parent changed during installation")
                publish(stage_fd, image.name, parent_fd, name)
            finally:
                os.close(stage_fd)
    finally:
        os.close(parent_fd)
    return {
        "schema": "simumonde-historical-navigation-install-v1",
        "target": target,
        "archive_sha256": archive_sha256,
        "native_sha256": digest(files[binary]),
        "directory": str(parent / name),
        "executable": binary,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("destination", type=Path)
    parser.add_argument("--archive-sha256", required=True)
    parser.add_argument("--target", required=True)
    args = parser.parse_args()
    try:
        result = install(args.archive, args.destination, args.archive_sha256, args.target)
    except (OSError, ValueError, tarfile.TarError):
        parser.exit(2, "historical navigation installation refused\n")
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
