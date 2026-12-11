#!/usr/bin/env python3
"""Check the executable headers in a pinned fictional P01 kit without running it."""
import argparse
import json
from pathlib import Path
import sys
import tarfile
import zipfile

from p01_recipient_inventory import inspect


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("kit", type=Path)
    parser.add_argument("--kit-sha256", required=True)
    parser.add_argument("--expect-revision", required=True)
    parser.add_argument("--expect-target", required=True)
    args = parser.parse_args()
    try:
        inventory = inspect(args.kit, args.kit_sha256, args.expect_revision,
                            args.expect_target, native_header=True)
    except (OSError, ValueError, TypeError, KeyError, tarfile.TarError, zipfile.BadZipFile) as error:
        parser.exit(2, f"P01 native kit header refused: {error}\n")
    report = {
        "schema": "simumonde-p01-native-kit-header-v1",
        "scope": "fictional-runtime-qualification",
        "revision": args.expect_revision,
        "target": args.expect_target,
        "kit_sha256": args.kit_sha256,
        "runtime_sha256": inventory["kit_members"]["runtime.tar"]["sha256"],
        "binary_sha256": inventory["runtime_members"][inventory["runtime_program"]]["sha256"],
        "native_header": inventory["native_header"],
        "executed": False,
        "host_abi_qualified": False,
        "publication_status": "not-authorized-by-this-record",
        "clinical_validation": False,
    }
    sys.stdout.buffer.write((json.dumps(report, sort_keys=True, separators=(",", ":"), ensure_ascii=True)
                             + "\n").encode("ascii"))


if __name__ == "__main__":
    main()
