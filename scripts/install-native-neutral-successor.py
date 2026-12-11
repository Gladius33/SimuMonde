#!/usr/bin/env python3
"""Inspect or install an exact canonical neutral recipient kit without running it."""
import argparse
import hashlib
import json
from pathlib import Path
import runpy
import shutil
import sys
import tarfile

HERE = Path(__file__).resolve().parent
PACK = runpy.run_path(str(HERE / "package-native-neutral-successor.py"))
CHECK = runpy.run_path(str(HERE / "verify-native-legacy-service-migration-bundle.py"))
require = PACK["require"]


def inspect(archive, expected, target):
    raw = PACK["read_regular"](archive, PACK["MAX"])
    require(hashlib.sha256(raw).hexdigest() == expected, "kit pin mismatch")
    files = CHECK["validate_archive"](raw, PACK)
    for name in PACK["BINARIES"].values():
        PACK["check_native"](files[name], target)
    pins = PACK["binary_pins"](files)
    require(len(set(pins.values())) == 3, "expected three exact independent operators")
    return files, {"schema": "simumonde-neutral-successor-kit-v1", "sha256": expected,
                   "target": target, "operators": pins, "members": len(files)}


def install(files, destination):
    # Exclusive publication root. A pre-existing path must not be touched;
    # all names and bytes were already validated before any file is created.
    destination.mkdir(mode=0o700, exist_ok=False)
    try:
        for directory in ("bin", "scripts"):
            (destination / directory).mkdir(mode=0o700)
        for relative, data in files.items():
            path = destination / relative
            with path.open("xb") as file:
                file.write(data)
            path.chmod(PACK["LAYOUT"][relative][0])
    except BaseException:
        shutil.rmtree(destination)
        raise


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
    except (OSError, ValueError, tarfile.TarError):
        parser.exit(2, "neutral successor kit refused\n")
    print(json.dumps(receipt, sort_keys=True))


if __name__ == "__main__":
    main()
