#!/usr/bin/env python3
"""Inspect or install an exact canonical neutral recipient kit without running it."""
import argparse
import hashlib
import json
from pathlib import Path
import runpy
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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--sha256", required=True)
    parser.add_argument("--target", required=True)
    args = parser.parse_args()
    try:
        _, receipt = inspect(args.archive, args.sha256, args.target)
    except (OSError, ValueError, tarfile.TarError):
        parser.exit(2, "neutral successor kit refused\n")
    print(json.dumps(receipt, sort_keys=True))


if __name__ == "__main__":
    main()
