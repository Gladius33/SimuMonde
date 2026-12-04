#!/usr/bin/env python3
"""Build a deterministic Linux kit for a separately qualified legacy queue handoff."""

import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import platform
import re
import stat
import sys
import tarfile

HERE = Path(__file__).resolve().parent
PROFILE = "simumonde-native-legacy-service-migration"
BINARY = "bin/simumonde-legacy-service-queue"
SCRIPTS = (
    "audit-legacy-capture.py",
    "export-legacy-game-queue.py",
    "legacy-journal-pins.py",
    "legacy-source-reader.py",
    "migrate-pinned-legacy-game-queue.py",
    "pinned-native-publication.py",
    "replay-legacy-v3-journal.mjs",
)
LAYOUT = {"QUICKSTART.md": (0o644, 32 * 1024), BINARY: (0o755, 64 * 1024**2)}
LAYOUT.update({f"scripts/{name}": (0o644, 128 * 1024) for name in SCRIPTS})
MAX_ARCHIVE_BYTES = 66 * 1024**2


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


def canonical_archive(files):
    return canonical_archive_for(files, LAYOUT)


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
    require(len(result) <= MAX_ARCHIVE_BYTES, "migration archive outside size bound")
    return result


def package(native_bin, native_sha256, target, output_dir):
    require(sys.platform.startswith("linux"), "the migration kit requires Linux")
    require(re.fullmatch(r"[a-f0-9]{64}", native_sha256) is not None, "expected a lowercase native SHA-256")
    binary = read_regular(Path(native_bin), LAYOUT[BINARY][1])
    require(digest(binary) == native_sha256, "native executable SHA-256 mismatch")
    check_native(binary, target)
    files = {BINARY: binary}
    for name in SCRIPTS:
        logical = f"scripts/{name}"
        files[logical] = read_regular(HERE / name, LAYOUT[logical][1])
    files["QUICKSTART.md"] = read_regular(
        HERE.parent / "docs/native-legacy-service-migration-bundle.md", LAYOUT["QUICKSTART.md"][1],
    )
    raw = canonical_archive(files)
    output_dir = Path(output_dir)
    output_dir.mkdir(parents=True, exist_ok=True)
    name = f"{PROFILE}-{target}.tar"
    pin = digest(raw)
    outputs = {output_dir / name: raw,
               output_dir / (name + ".sha256"): f"{pin}  {name}\n".encode("ascii")}
    created = []
    try:
        for path, payload in outputs.items():
            with path.open("xb") as file:
                created.append(path)
                file.write(payload)
    except BaseException:
        for path in reversed(created):
            path.unlink(missing_ok=True)
        raise
    return {"archive": name, "sha256": pin, "native_sha256": native_sha256, "target": target}


def add_arguments(parser):
    parser.add_argument("--native-bin", type=Path, required=True)
    parser.add_argument("--native-sha256", required=True, metavar="TRUSTED_NATIVE_SHA256")
    parser.add_argument("--target", required=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    add_arguments(parser)
    parser.add_argument("--output-dir", type=Path, required=True)
    args = parser.parse_args()
    try:
        result = package(args.native_bin, args.native_sha256, args.target, args.output_dir)
    except (OSError, ValueError, tarfile.TarError):
        parser.exit(2, "legacy service migration packaging refused\n")
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
