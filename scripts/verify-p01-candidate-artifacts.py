#!/usr/bin/env python3
"""Check P01 candidate ZIP/TAR bytes offline without running their contents."""

import argparse
import json
from pathlib import Path
import sys
import tarfile
import zipfile

from p01_candidate_artifact_bytes import verify_candidate


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("matrix", type=Path)
    parser.add_argument("--expect-matrix-sha256", required=True)
    parser.add_argument("--expect-revision", required=True)
    parser.add_argument("--kit", metavar="TARGET=ZIP", required=True, action="append")
    parser.add_argument("--allow-partial", action="store_true")
    parser.add_argument("--expect-installer-sha256")
    parser.add_argument("--verify-native-headers", action="store_true",
                        help="also check actual executable format and architecture without running it")
    args = parser.parse_args()
    try:
        report = verify_candidate(args.matrix, args.expect_matrix_sha256, args.expect_revision,
                                  args.kit, allow_partial=args.allow_partial,
                                  expected_installer=args.expect_installer_sha256,
                                  native_headers=args.verify_native_headers)
    except (OSError, ValueError, TypeError, KeyError, tarfile.TarError, zipfile.BadZipFile) as error:
        parser.exit(2, f"P01 candidate artifact bytes rejected: {error}\n")
    sys.stdout.buffer.write((json.dumps(report, sort_keys=True, separators=(",", ":"), ensure_ascii=True)
                             + "\n").encode("ascii"))


if __name__ == "__main__":
    main()
