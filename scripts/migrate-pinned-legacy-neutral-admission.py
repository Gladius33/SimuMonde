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


def handoff(source, source_sha, native_bin, native_sha, destination, *, layout, place,
            journal=None, capture_pins=None, compaction=None, predecessor=None):
    exporter = runpy.run_path(str(HERE / "export-legacy-neutral-admission.py"))
    selection = dict(layout=layout, place=place)
    if source_sha is not None:
        if any(path is not None for path in (journal, capture_pins, compaction, predecessor)):
            raise ValueError("bare mode must not be mixed with capture evidence")
        projection = exporter["export"](source, source_sha, **selection)
    else:
        projection = exporter["export_capture"](
            source, journal, capture_pins, compaction=compaction, predecessor=predecessor,
            **selection,
        )
    publish = runpy.run_path(str(HERE / "pinned-native-publication.py"))["publish_projection"]
    return publish(projection, native_bin, native_sha, destination, profile="neutral-admission-venue")


def main():
    parser = QuietParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("destination", type=Path)
    parser.add_argument("--known-layout", required=True, choices=["v0.4.126-base"])
    parser.add_argument("--place", required=True, choices=["market", "clinic"])
    trust = parser.add_mutually_exclusive_group(required=True)
    trust.add_argument("--source-sha256", metavar="TRUSTED_SOURCE_SHA256")
    trust.add_argument("--capture-pins", type=Path, metavar="TRUSTED_CAPTURE_PINS")
    parser.add_argument("--legacy-journal", type=Path, metavar="BASE.journal")
    parser.add_argument("--legacy-compaction-intent", type=Path, metavar="BASE.compact")
    parser.add_argument("--legacy-compaction-predecessor", type=Path, metavar="COPIED_BASE")
    parser.add_argument("--native-bin", type=Path, required=True)
    parser.add_argument("--native-sha256", required=True, metavar="TRUSTED_NATIVE_SHA256")
    args = parser.parse_args()
    try:
        result = handoff(
            args.source, args.source_sha256, args.native_bin, args.native_sha256, args.destination,
            layout=args.known_layout, place=args.place, journal=args.legacy_journal,
            capture_pins=args.capture_pins, compaction=args.legacy_compaction_intent,
            predecessor=args.legacy_compaction_predecessor,
        )
    except (OSError, ValueError, KeyError, TypeError, RecursionError, OverflowError, subprocess.SubprocessError):
        print("admission handoff refused: trusted inputs or exclusive publication did not verify",
              file=sys.stderr)
        return 2
    sys.stdout.buffer.write(result)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
