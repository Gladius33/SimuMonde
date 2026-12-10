#!/usr/bin/env python3
"""Inspect a neutral-admission migration kit against two independent pins."""

import argparse
from pathlib import Path
import json
import re
import runpy
import sys
import tarfile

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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--archive-sha256", required=True)
    parser.add_argument("--native-sha256", required=True)
    parser.add_argument("--target", required=True)
    parser.add_argument("--admission-map", action="store_true")
    args = parser.parse_args()
    try:
        report, _, _ = inspect(args.archive, args.archive_sha256, args.native_sha256,
                               args.target, args.admission_map)
    except (OSError, ValueError, tarfile.TarError):
        parser.exit(2, "neutral admission recipient verification refused\n")
    print(json.dumps(report, sort_keys=True))


if __name__ == "__main__":
    main()
