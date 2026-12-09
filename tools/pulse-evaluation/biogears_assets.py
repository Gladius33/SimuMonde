"""Exact separately provisioned BioGears SDK objects used by local study kits."""
import hashlib
import json
import os
from pathlib import Path
import stat


FIXED_LIBS = {
    "libbiogears.so.8.2": "7eed601dcc64335b030c7d1f0681ce062f969cdbe3a5d7c1f826ff8fce5cb836",
    "libbiogears_cdm.so.8.2": "fecac82c17eab1e2c37e4e20c48522fd89ab4c66ef5cb8c7df326aaf2a59c318",
    "libbiogears_io.so.8.2": "119045e227f71d3dd94e405289b667e29414dabe7b1d98ddee1d038ce17c3194",
}
LIMIT = 16 * 1024 * 1024


def fingerprint():
    raw = (json.dumps(FIXED_LIBS, sort_keys=True, separators=(",", ":"), ensure_ascii=True) + "\n").encode("ascii")
    return hashlib.sha256(raw).hexdigest()


def read_pinned(path, expected):
    info = path.lstat()
    if not stat.S_ISREG(info.st_mode) or not 0 < info.st_size <= LIMIT:
        raise ValueError("BioGears SDK input is not a bounded regular file")
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0)
    with os.fdopen(os.open(path, flags), "rb") as source:
        opened = os.fstat(source.fileno())
        if not stat.S_ISREG(opened.st_mode) or not os.path.samestat(info, opened):
            raise ValueError("BioGears SDK input changed before read")
        raw = source.read(LIMIT + 1)
    if len(raw) != info.st_size or hashlib.sha256(raw).hexdigest() != expected:
        raise ValueError("BioGears SDK object does not match the pinned bytes")
    return raw


def stage(sdk, destination):
    sdk = Path(sdk).resolve(strict=True)
    if not sdk.is_dir():
        raise ValueError("BioGears SDK directory required")
    objects = {name: read_pinned(sdk / name, digest) for name, digest in FIXED_LIBS.items()}
    destination.mkdir(mode=0o700)
    for name, raw in objects.items():
        path = destination / name
        with path.open("xb") as target:
            target.write(raw)
        path.chmod(0o400)
    return fingerprint()


def verify_staged(directory, expected):
    """Check the closed set of separately provisioned SDK bytes after a run."""
    directory = Path(directory)
    if not stat.S_ISDIR(directory.lstat().st_mode):
        raise ValueError("staged BioGears SDK directory changed")
    if set(os.listdir(directory)) != set(FIXED_LIBS) or fingerprint() != expected:
        raise ValueError("staged BioGears SDK inventory changed")
    for name, digest in FIXED_LIBS.items():
        read_pinned(directory / name, digest)
