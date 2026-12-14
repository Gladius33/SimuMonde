#!/usr/bin/env python3
"""Check one fictional P01 kit, installer and SBOM before any handoff decision."""

import argparse
import hmac
from pathlib import Path
import re
import runpy
import sys
import tarfile
import zipfile

from p01_recipient_inventory import SCRIPTS, inspect


def review(kit, kit_pin, installer_pin, bom_path, revision, target):
    if re.fullmatch(r"[a-f0-9]{64}", installer_pin) is None:
        raise ValueError("expected independent lowercase installer SHA-256")
    inventory = inspect(kit, kit_pin, revision, target, native_header=True)
    kit_files = inventory["kit_members"]
    actual_installer = kit_files["install-p01-runtime.py"]["sha256"]
    if not hmac.compare_digest(actual_installer, installer_pin):
        raise ValueError("packaged installer differs from the independent installer pin")
    sbom = runpy.run_path(str(SCRIPTS / "p01-standalone-sbom.py"))
    bom_pin = sbom["compare_bom"](inventory, bom_path)
    return {
        "schema": "simumonde-p01-recipient-kit-review-v1",
        "scope": "fictional-runtime-packaged-files-only",
        "revision": inventory["revision"], "target": inventory["target"],
        "kit_sha256": inventory["kit_sha256"],
        "runtime_sha256": kit_files["runtime.tar"]["sha256"],
        "binary_sha256": inventory["runtime_members"][inventory["runtime_program"]]["sha256"],
        "installer_sha256": actual_installer,
        "bom_sha256": bom_pin,
        "packaged_file_count": len(kit_files) + len(inventory["runtime_members"]),
        "composition": "incomplete",
        "native_header": inventory["native_header"],
        "packaged_content_executed": False,
        "host_abi_qualified": False,
        "clinical_validation": False,
        "publication_status": "not-authorized-by-this-record",
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("kit", type=Path)
    parser.add_argument("--kit-sha256", required=True)
    parser.add_argument("--installer-sha256", required=True)
    parser.add_argument("--bom", required=True, type=Path)
    parser.add_argument("--expect-revision", required=True)
    parser.add_argument("--expect-target", required=True)
    args = parser.parse_args()
    try:
        report = review(args.kit, args.kit_sha256, args.installer_sha256, args.bom,
                        args.expect_revision, args.expect_target)
        sbom = runpy.run_path(str(SCRIPTS / "p01-standalone-sbom.py"))
        sys.stdout.buffer.write(sbom["encode"](report))
    except (OSError, ValueError, TypeError, KeyError, RecursionError, tarfile.TarError, zipfile.BadZipFile) as error:
        parser.exit(2, f"P01 kit review refused: {error}\n")


if __name__ == "__main__":
    main()
