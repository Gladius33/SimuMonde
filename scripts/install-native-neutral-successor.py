#!/usr/bin/env python3
"""Inspect or install an exact canonical neutral recipient kit without running it."""
import argparse
import ctypes
import errno
import hashlib
import io
import os
import platform
import re
import json
from pathlib import Path
import stat
import shutil
import sys
import tarfile
import tempfile

MAX = 66 * 1024**2
BINARIES = {
    "navigation": "bin/simumonde-historical-navigation",
    "admission": "bin/simumonde-admission-map",
    "scenario": "bin/simumonde-scenario",
}
SCRIPTS = (
    "continue-neutral-rng-cut.py",
    "continue-neutral-world-cut.py",
    "export-legacy-neutral-admission.py",
    "export-legacy-rng-state.py",
    "extend-neutral-cut-rng.py",
    "fork-neutral-carrier.py",
    "legacy-journal-pins.py",
    "legacy-source-reader.py",
    "migrate-pinned-legacy-navigation.py",
    "pinned-native-publication.py",
    "receive-neutral-rng-successor.py",
    "receive-neutral-world-cut.py",
    "reopen-neutral-successor-carrier.py",
    "replay-legacy-v3-journal.mjs",
    "review-frozen-neutral-cut.py",
    "review-neutral-world-cut.py",
    "seed-scenario-from-legacy-rng.py",
)
LAYOUT = {name: (0o755, 24 * 1024**2) for name in BINARIES.values()}
LAYOUT.update({f"scripts/{name}": (0o644, 128 * 1024) for name in SCRIPTS})
LAYOUT["QUICKSTART.md"] = (0o644, 32 * 1024)
NATIVE_READBACK = "scripts/reopen-neutral-successor-carrier.py"
DETACHED_FORK = "scripts/fork-neutral-carrier.py"
FROZEN_REVIEW = "scripts/review-frozen-neutral-cut.py"
CAPACITY_FORK = "scripts/fork-neutral-world-capacity.py"
LAYOUT_V4 = dict(LAYOUT)
LAYOUT[CAPACITY_FORK] = (0o644, 128 * 1024)
LAYOUT_V3 = {name: mode for name, mode in LAYOUT_V4.items() if name != FROZEN_REVIEW}
LAYOUT_V2 = {name: mode for name, mode in LAYOUT_V3.items() if name != DETACHED_FORK}
LAYOUT_V1 = {name: mode for name, mode in LAYOUT_V2.items() if name != NATIVE_READBACK}
LAYOUT_V5 = dict(LAYOUT)
PAIR_RECEIPT = "scripts/receive-neutral-successor-member.py"
LAYOUT[PAIR_RECEIPT] = (0o644, 128 * 1024)
KIT_LAYOUTS = {1: LAYOUT_V1, 2: LAYOUT_V2, 3: LAYOUT_V3,
               4: LAYOUT_V4, 5: LAYOUT_V5, 6: LAYOUT}


def kit_version(files):
    matching = [number for number, layout in KIT_LAYOUTS.items() if set(files) == set(layout)]
    require(len(matching) == 1, "unexpected recipient kit layout")
    return matching[0]


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def read_regular(path, bound):
    listed = path.lstat()
    require(stat.S_ISREG(listed.st_mode) and 0 < listed.st_size <= bound, "input must be a bounded regular file")
    flags = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK
    with os.fdopen(os.open(path, flags), "rb") as stream:
        opened = os.fstat(stream.fileno())
        require(stat.S_ISREG(opened.st_mode) and os.path.samestat(listed, opened)
                and 0 < opened.st_size <= bound, "input changed while opening")
        raw = stream.read(opened.st_size + 1)
        after = os.fstat(stream.fileno())
        require(len(raw) == opened.st_size
                and (after.st_size, after.st_mtime_ns, after.st_ctime_ns)
                == (opened.st_size, opened.st_mtime_ns, opened.st_ctime_ns),
                "input changed while reading")
    return raw


def check_native(raw, target):
    require(sys.platform.startswith("linux"), "the migration kit must be built and verified on Linux")
    match = re.fullmatch(r"(x86_64|aarch64)-unknown-linux-(gnu|musl)", target)
    require(match is not None, "unsupported native Linux target")
    architecture = match.group(1)
    require(platform.machine().lower() == architecture, "Linux target does not match the host architecture")
    machine = {"x86_64": 62, "aarch64": 183}[architecture]
    require(len(raw) >= 64 and raw[:7] == b"\x7fELF\x02\x01\x01"
            and int.from_bytes(raw[18:20], "little") == machine,
            "trusted executable does not have the requested native ELF architecture")


def canonical_archive_for(files, layout):
    require(set(files) == set(layout), "unexpected migration kit member set")
    manifest = "".join(f"{digest(files[name])}  {name}\n" for name in sorted(files)).encode("ascii")
    buffer = io.BytesIO()
    with tarfile.open(fileobj=buffer, mode="w", format=tarfile.USTAR_FORMAT) as archive:
        for name, raw in sorted((files | {"SHA256SUMS": manifest}).items()):
            mode, bound = layout.get(name, (0o644, 4096))
            require(0 < len(raw) <= bound, "member outside size bounds")
            member = tarfile.TarInfo(name)
            member.size = len(raw)
            member.mode = mode
            member.mtime = 0
            archive.addfile(member, io.BytesIO(raw))
    result = buffer.getvalue()
    require(len(result) <= MAX, "migration archive outside size bound")
    return result


def canonical_archive(files):
    return canonical_archive_for(files, KIT_LAYOUTS[kit_version(files)])


def binary_pins(files):
    return {role: digest(files[name]) for role, name in BINARIES.items()}


def validate_archive(raw):
    layout = LAYOUT
    files = {}
    manifest = None
    with tarfile.open(fileobj=io.BytesIO(raw), mode="r:") as archive:
        for index, member in enumerate(archive):
            name = member.name
            require(index <= len(layout) and name not in files and member.isfile(),
                    "duplicate or invalid kit member")
            require((name == "SHA256SUMS" and manifest is None) or name in layout,
                    "kit contains an unexpected path")
            mode, maximum = layout.get(name, (0o644, 4096))
            require(member.mode == mode and 0 < member.size <= maximum, "kit member outside bounds")
            with archive.extractfile(member) as source:
                data = source.read(maximum + 1)
            require(len(data) == member.size, "kit member length mismatch")
            if name == "SHA256SUMS":
                manifest = data
            else:
                files[name] = data
    version_layout = KIT_LAYOUTS[kit_version(files)]
    require(manifest is not None and canonical_archive_for(files, version_layout) == raw,
            "kit is missing files or is noncanonical; checksums did not verify")
    return files


def inspect(archive, expected, target):
    raw = read_regular(archive, MAX)
    require(hashlib.sha256(raw).hexdigest() == expected, "kit pin mismatch")
    files = validate_archive(raw)
    for name in BINARIES.values():
        check_native(files[name], target)
    pins = binary_pins(files)
    require(len(set(pins.values())) == 3, "expected three exact independent operators")
    version = kit_version(files)
    return files, {"schema": f"simumonde-neutral-successor-kit-v{version}", "sha256": expected,
                   "target": target, "operators": pins, "members": len(files)}


class InstallationUncertain(OSError):
    """The complete root is visible but its directory sync did not succeed."""


def publish_noreplace(parent, source, destination):
    # The supported receiver is Linux. An unavailable kernel/filesystem
    # primitive is a refusal, never a fallback to a clobbering rename.
    libc = ctypes.CDLL(None, use_errno=True)
    try:
        rename = libc.renameat2
    except AttributeError as exc:
        raise OSError(errno.ENOTSUP, "exclusive directory rename unavailable") from exc
    rename.argtypes = [ctypes.c_int, ctypes.c_char_p, ctypes.c_int, ctypes.c_char_p, ctypes.c_uint]
    rename.restype = ctypes.c_int
    if rename(parent, os.fsencode(source), parent, os.fsencode(destination), 1) != 0:
        code = ctypes.get_errno()
        raise OSError(code, os.strerror(code))


def sync_directory(path):
    fd = os.open(path, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


def assert_same_named_parent(parent, destination):
    listed = destination.parent.stat(follow_symlinks=False)
    if not os.path.samestat(listed, os.fstat(parent)):
        raise OSError(errno.ESTALE, "installation parent changed")


def install(files, destination):
    # All archive bytes were verified before staging. Work relative to the
    # opened parent so a replacement of its pathname cannot redirect publication.
    require(destination.name not in ("", ".", ".."), "invalid destination")
    parent = os.open(destination.parent, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    stage = None
    try:
        root = Path(f"/proc/self/fd/{parent}")
        try:
            os.stat(destination.name, dir_fd=parent, follow_symlinks=False)
        except FileNotFoundError:
            pass
        else:
            raise FileExistsError(errno.EEXIST, "installation destination already exists")
        stage = Path(tempfile.mkdtemp(prefix=".simumonde-stage-", dir=root))
        for directory in ("bin", "scripts"):
            (stage / directory).mkdir(mode=0o700)
        for relative, data in files.items():
            with (stage / relative).open("xb") as file:
                file.write(data)
                os.fchmod(file.fileno(), LAYOUT[relative][0])
                file.flush()
                os.fsync(file.fileno())
        for directory in ("bin", "scripts"):
            sync_directory(stage / directory)
        sync_directory(stage)
        candidate = stage.stat(follow_symlinks=False)
        assert_same_named_parent(parent, destination)
        publish_noreplace(parent, stage.name, destination.name)
        stage = None
        try:
            os.fsync(parent)
            assert_same_named_parent(parent, destination)
            installed = os.stat(destination.name, dir_fd=parent, follow_symlinks=False)
            if not os.path.samestat(candidate, installed):
                raise OSError(errno.ESTALE, "installed directory no longer matches the staged kit")
        except OSError as exc:
            raise InstallationUncertain("published install directory was not confirmed") from exc
    finally:
        try:
            if stage is not None:
                shutil.rmtree(stage)
        finally:
            os.close(parent)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--sha256", required=True)
    parser.add_argument("--target", required=True)
    parser.add_argument("--destination", type=Path)
    args = parser.parse_args()
    try:
        files, receipt = inspect(args.archive, args.sha256, args.target)
        if args.destination is not None:
            install(files, args.destination)
        receipt["installed"] = args.destination is not None
    except InstallationUncertain:
        parser.exit(3, f"neutral successor kit publication uncertain (archive {args.sha256})\n")
    except (OSError, ValueError, tarfile.TarError):
        parser.exit(2, "neutral successor kit refused\n")
    print(json.dumps(receipt, sort_keys=True))


if __name__ == "__main__":
    main()
