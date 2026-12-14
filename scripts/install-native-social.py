#!/usr/bin/env python3
"""Inspect or install an independently pinned Linux household kit without running it."""

import argparse
import hmac
import json
from pathlib import Path
import re
import runpy
import sys
import tarfile

HERE = Path(__file__).resolve().parent


def inspect(archive, archive_pin, native_pin, target, *, legacy_review):
    tools = runpy.run_path(str(HERE / "package-native-social.py"))
    io_checks = runpy.run_path(str(HERE / "package-native-legacy-service-migration.py"))
    validate = runpy.run_path(str(HERE / "verify-native-legacy-service-migration-bundle.py"))["validate_archive"]
    require, digest = io_checks["require"], io_checks["digest"]
    require(all(re.fullmatch(r"[a-f0-9]{64}", pin) for pin in (archive_pin, native_pin)),
            "independently obtained lowercase SHA-256 pins are required")
    raw = io_checks["read_regular"](archive, io_checks["MAX_ARCHIVE_BYTES"])
    require(hmac.compare_digest(digest(raw), archive_pin), "archive SHA-256 mismatch")
    layout = tools["recipient_layout"](legacy_review)
    files = validate(raw, {
        "LAYOUT": layout, "require": require,
        "canonical_archive": lambda content: tools["canonical_recipient_archive"](content, layout),
    })
    binary = files[f"bin/{tools['NAME']}"]
    require(hmac.compare_digest(digest(binary), native_pin), "native binary SHA-256 mismatch")
    io_checks["check_native"](binary, target)
    files["SHA256SUMS"] = "".join(f"{digest(files[name])}  {name}\n"
                               for name in sorted(files)).encode("ascii")
    report = {
        "schema": "simumonde-social-recipient-v1",
        "profile": "social-legacy-review" if legacy_review else "social",
        "archive_sha256": archive_pin, "native_sha256": native_pin, "target": target,
        "member_count": len(files), "executed": False, "installed": False,
        "full_world_import": False,
    }
    return report, files, {name: layout.get(name, (0o644, 4096))[0] for name in files}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--archive-sha256", required=True)
    parser.add_argument("--native-sha256", required=True)
    parser.add_argument("--target", required=True)
    parser.add_argument("--legacy-review", action="store_true")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--install", type=Path)
    mode.add_argument("--verify-install", type=Path)
    args = parser.parse_args()
    try:
        # The existing recipient publisher stages only caller-selected bytes,
        # refuses replacement, and verifies a named tree without following links.
        boundary = runpy.run_path(str(HERE / "install-native-neutral-admission-migration.py"))
        report, files, modes = inspect(args.archive, args.archive_sha256, args.native_sha256,
                                       args.target, legacy_review=args.legacy_review)
        if args.install is not None:
            boundary["install"](args.install, files, modes)
            report["installed"] = True
        if args.verify_install is not None:
            boundary["verify_installed"](args.verify_install, files, modes)
            report["existing_install_verified"] = True
    except (OSError, ValueError, tarfile.TarError):
        print("Household kit recipient verification refused.", file=sys.stderr)
        return 2
    print(json.dumps(report, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
