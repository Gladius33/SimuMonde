#!/usr/bin/env python3
"""Read-only integrity audit or dry-run removal plan for an installed scenario prefix."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import runpy
import stat
import tarfile

HERE = Path(__file__).resolve().parent
LIMIT = 64
DIRECTORY_FLAGS = os.O_RDONLY | getattr(os, "O_DIRECTORY", 0) | getattr(os, "O_NOFOLLOW", 0)


def fingerprint(info):
    return (info.st_dev, info.st_ino, info.st_mode, info.st_nlink, info.st_size,
            info.st_ctime_ns, info.st_mtime_ns)


def open_prefix(path):
    if (os.name != "posix" or not all(hasattr(os, flag) for flag in
                                     ("O_DIRECTORY", "O_NOFOLLOW", "O_NONBLOCK"))
            or os.open not in os.supports_dir_fd or os.scandir not in os.supports_fd):
        raise ValueError("this host does not provide the required descriptor-relative no-follow audit")
    absolute = path.absolute()
    if not absolute.parts[1:] or ".." in absolute.parts:
        raise ValueError("use a non-root physical prefix path without '..'")
    fd = os.open(absolute.anchor, DIRECTORY_FLAGS)
    try:
        for component in absolute.parts[1:]:
            next_fd = os.open(component, DIRECTORY_FLAGS, dir_fd=fd)
            os.close(fd)
            fd = next_fd
        return fd
    except BaseException:
        os.close(fd)
        raise


def compare_file(directory, name, seen, original, mode):
    if not stat.S_ISREG(seen.st_mode):
        return "not-ordinary-file"
    if seen.st_nlink != 1:
        return "shared-hardlink"
    if stat.S_IMODE(seen.st_mode) != mode or seen.st_size != len(original):
        return "mode-or-size-differs"
    flags = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK
    with os.fdopen(os.open(name, flags, dir_fd=directory), "rb") as stream:
        if fingerprint(os.fstat(stream.fileno())) != fingerprint(seen):
            raise ValueError("installed path changed while opening")
        data = stream.read(len(original) + 1)
        if fingerprint(os.fstat(stream.fileno())) != fingerprint(seen):
            raise ValueError("installed file changed during audit")
    if fingerprint(os.stat(name, dir_fd=directory, follow_symlinks=False)) != fingerprint(seen):
        raise ValueError("installed path changed during audit")
    return None if data == original else "content-differs"


def audit_windows(prefix, expected):
    # Load the native helper only on Windows. The POSIX descriptor-relative
    # implementation below remains unchanged.
    win = runpy.run_path(str(HERE / "windows-core-audit-handles.py"))
    open_root, child, names, info, contents = (win[name] for name in
        ("open_prefix", "child", "names", "info", "contents"))
    exact, preserved, missing, blocked = [], [], [], []
    inspected = 0

    def scan(directory, name_prefix, paths, device):
        nonlocal inspected
        before = info(directory)
        try:
            seen_names = names(directory, LIMIT - inspected)
        except ValueError as error:
            if str(error) == "Windows directory entry limit exceeded":
                raise ValueError(f"installed inventory exceeds {LIMIT} entries") from error
            raise
        inspected += len(seen_names)
        if inspected > LIMIT:
            raise ValueError(f"installed inventory exceeds {LIMIT} entries")
        first = {path.split("/", 1)[0] for path in paths}
        for name in sorted(seen_names | first):
            relative = name_prefix + name
            descendants = {path.split("/", 1)[1] for path in paths if path.startswith(name + "/")}
            if name not in seen_names:
                missing.extend([relative] if not descendants else
                               [f"{relative}/{entry}" for entry in sorted(descendants)])
                continue
            if name not in first:
                preserved.append({"path": relative, "reason": "foreign-path-not-traversed"})
                continue
            reason = None
            with child(directory, name) as held:
                stamp = info(held)
                if stamp.reparse:
                    reason = "reparse-point-not-followed"
                elif stamp.device or stamp.identity[0] != device:
                    reason = "foreign-device-not-traversed"
                elif descendants:
                    if stamp.directory:
                        scan(held, relative + "/", descendants, device)
                    else:
                        reason = "not-ordinary-directory"
                elif stamp.directory:
                    reason = "not-ordinary-file"
                elif stamp.links != 1:
                    reason = "shared-hardlink"
                elif stamp.size != len(expected[relative]):
                    reason = "size-differs"
                elif contents(held, len(expected[relative]) + 1) != expected[relative]:
                    reason = "content-differs"
                if info(held) != stamp:
                    raise ValueError("installed child changed during audit")
                with child(directory, name) as again:
                    if info(again) != stamp:
                        raise ValueError("installed path changed during audit")
            if reason is None:
                if not descendants:
                    exact.append({"path": relative, "sha256": hashlib.sha256(expected[relative]).hexdigest()})
            else:
                preserved.append({"path": relative, "reason": reason})
                blocked.extend(f"{relative}/{entry}" for entry in sorted(descendants))
        if info(directory) != before:
            raise ValueError("installed directory changed during audit")

    prefix = prefix.absolute()
    with open_root(prefix) as root:
        stamp = info(root)
        if not stamp.directory or stamp.reparse or stamp.device:
            raise ValueError("prefix is not an ordinary directory")
        scan(root, "", set(expected), stamp.identity[0])
        with open_root(prefix) as again:
            if info(again) != stamp:
                raise ValueError("prefix changed during audit")
    return {
        "intact": not (preserved or missing or blocked),
        "exact_files": sorted(exact, key=lambda item: item["path"]),
        "preserve": sorted(preserved, key=lambda item: item["path"]),
        "missing": sorted(missing),
        "blocked": sorted(blocked),
        "permission_model": "windows-no-posix-mode",
    }


def audit(prefix, expected, modes):
    if os.name == "nt":
        return audit_windows(prefix, expected)
    files, preserved, missing, blocked = [], [], [], []
    inspected = 0

    def scan(directory, name_prefix, paths, device):
        nonlocal inspected
        before = fingerprint(os.fstat(directory))
        names = set()
        with os.scandir(directory) as entries:
            for entry in entries:
                inspected += 1
                if inspected > LIMIT:
                    raise ValueError(f"installed inventory exceeds {LIMIT} entries")
                names.add(entry.name)
        first = {path.split("/", 1)[0] for path in paths}
        for name in sorted(names | first):
            relative = name_prefix + name
            descendants = {path.split("/", 1)[1] for path in paths if path.startswith(name + "/")}
            if name not in names:
                missing.extend([relative] if not descendants else
                               [f"{relative}/{child}" for child in sorted(descendants)])
                continue
            seen = os.stat(name, dir_fd=directory, follow_symlinks=False)
            if stat.S_ISLNK(seen.st_mode):
                reason = "symlink-not-followed"
            elif name not in first:
                reason = "foreign-path-not-traversed"
            elif seen.st_dev != device:
                reason = "foreign-device-not-traversed"
            elif descendants:
                if stat.S_ISDIR(seen.st_mode):
                    child_fd = os.open(name, DIRECTORY_FLAGS, dir_fd=directory)
                    try:
                        if fingerprint(os.fstat(child_fd)) != fingerprint(seen):
                            raise ValueError("installed directory changed during audit")
                        scan(child_fd, relative + "/", descendants, device)
                    finally:
                        os.close(child_fd)
                    if fingerprint(os.stat(name, dir_fd=directory, follow_symlinks=False)) != fingerprint(seen):
                        raise ValueError("installed directory changed during audit")
                    continue
                reason = "not-ordinary-directory"
            else:
                reason = compare_file(directory, name, seen, expected[relative], modes[relative])
                if reason is None:
                    files.append({"path": relative, "sha256": hashlib.sha256(expected[relative]).hexdigest()})
                    continue
            preserved.append({"path": relative, "reason": reason})
            blocked.extend(f"{relative}/{child}" for child in sorted(descendants))
        if fingerprint(os.fstat(directory)) != before:
            raise ValueError("installed directory changed during audit")

    fd = open_prefix(prefix)
    try:
        initial = os.fstat(fd)
        scan(fd, "", set(expected), initial.st_dev)
        again = open_prefix(prefix)
        try:
            if not os.path.samestat(os.fstat(again), initial):
                raise ValueError("prefix changed during audit")
        finally:
            os.close(again)
    finally:
        os.close(fd)
    return {
        "intact": not (preserved or missing or blocked),
        "exact_files": sorted(files, key=lambda item: item["path"]),
        "preserve": sorted(preserved, key=lambda item: item["path"]),
        "missing": sorted(missing),
        "blocked": sorted(blocked),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=["verify-prefix", "plan-removal"])
    parser.add_argument("--archive", required=True, type=Path)
    parser.add_argument("--prefix", required=True, type=Path)
    parser.add_argument("--target", required=True)
    parser.add_argument("--sha256", required=True, help="independently obtained trusted archive pin")
    args = parser.parse_args()
    try:
        bundle = runpy.run_path(str(HERE / "verify-native-core-scenario-bundle.py"))
        bundle["native_target"](args.target)
        tools = runpy.run_path(str(HERE / "install-native-core-scenario.py"))
        packager = runpy.run_path(str(HERE / "package-native-core-scenario.py"))
        binary = f"bin/{packager['executable_name'](args.target)}"
        expected, modes = tools["verify"](args.archive, args.target, binary, args.sha256)
        verdict = audit(args.prefix, expected, modes)
    except (OSError, ValueError, tarfile.TarError) as error:
        parser.exit(1, f"core scenario audit refused: {error}\n")
    report = verdict | {"operation": args.command, "sha256": args.sha256, "target": args.target,
                       "status": "intact" if verdict["intact"] else "diverged", "writes": False}
    if args.command == "plan-removal":
        report["removal_candidates"] = report.pop("exact_files")
    print(json.dumps(report, sort_keys=True))
    return 0 if verdict["intact"] else 2


if __name__ == "__main__":
    raise SystemExit(main())
