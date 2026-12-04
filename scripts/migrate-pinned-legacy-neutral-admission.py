#!/usr/bin/env python3
"""Publish a verified, single-venue native cut without overwriting existing files."""
import argparse
from pathlib import Path
import runpy
import subprocess
import sys

HERE = Path(__file__).resolve().parent


class QuietParser(argparse.ArgumentParser):
    def error(self, _message):
        self.exit(2, "admission handoff refused: invalid arguments\n")


def main():
    parser = QuietParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("destination", type=Path)
    parser.add_argument("--known-layout", required=True, choices=["v0.4.126-base"])
    parser.add_argument("--place", required=True, choices=["market", "clinic"])
    parser.add_argument("--source-sha256", required=True, metavar="TRUSTED_SOURCE_SHA256")
    parser.add_argument("--native-bin", type=Path, required=True)
    parser.add_argument("--native-sha256", required=True, metavar="TRUSTED_NATIVE_SHA256")
    args = parser.parse_args()
    try:
        export = runpy.run_path(str(HERE / "export-legacy-neutral-admission.py"))["export"]
        projection = export(args.source, args.source_sha256, layout=args.known_layout, place=args.place)
        publish = runpy.run_path(str(HERE / "pinned-native-publication.py"))["publish_projection"]
        result = publish(projection, args.native_bin, args.native_sha256, args.destination,
                         profile="neutral-admission-venue")
    except (OSError, ValueError, KeyError, TypeError, RecursionError, OverflowError, subprocess.SubprocessError):
        print("admission handoff refused: trusted inputs or exclusive publication did not verify",
              file=sys.stderr)
        return 2
    sys.stdout.buffer.write(result)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
