#!/usr/bin/env python3
"""Verify a frozen game save and native Linux executable, then publish one queue checkpoint."""
import argparse
from pathlib import Path
import runpy
import subprocess
import sys

HERE = Path(__file__).resolve().parent


class QuietParser(argparse.ArgumentParser):
    def error(self, _message):
        self.exit(2, "queue handoff refused: invalid arguments\n")


def handoff(source, source_sha, native_bin, native_sha, destination, *, journal=None,
            capture_pins=None, compaction=None, predecessor=None):
    if not sys.platform.startswith("linux"):
        raise ValueError("the pinned native handoff expects the Linux package")
    bare = source_sha is not None
    paired = journal is not None and capture_pins is not None
    if bare == paired or (bare and any(item is not None for item in
                                       (journal, capture_pins, compaction, predecessor))):
        raise ValueError("select either a pinned bare source or one pinned frozen pair")
    if predecessor is not None and compaction is None:
        raise ValueError("a predecessor copy requires explicit compaction evidence")

    # Keep both the source projection and the exact executable bytes in
    # memory. The selected path is never executed after reopening it.
    exporter = runpy.run_path(str(HERE / "export-legacy-game-queue.py"))
    if bare:
        projection = exporter["export"](source, source_sha, include_count=True)
    else:
        projection = exporter["export_capture"](
            source, journal, capture_pins, compaction=compaction, predecessor=predecessor,
            include_count=True,
        )
    publish = runpy.run_path(str(HERE / "pinned-native-publication.py"))["publish_projection"]
    return publish(projection, native_bin, native_sha, destination, profile="legacy-gameplay-service-queue")

def main():
    parser = QuietParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("destination", type=Path)
    trust = parser.add_mutually_exclusive_group(required=True)
    trust.add_argument("--source-sha256", metavar="TRUSTED_SOURCE_SHA256")
    trust.add_argument("--capture-pins", type=Path, metavar="TRUSTED_CAPTURE_PINS")
    parser.add_argument("--legacy-journal", type=Path, metavar="FROZEN_SIBLING_JOURNAL")
    parser.add_argument("--legacy-compaction-intent", type=Path, metavar="EXACT_SIBLING_INTENT")
    parser.add_argument("--legacy-compaction-predecessor", type=Path, metavar="RETAINED_PREDECESSOR")
    parser.add_argument("--native-bin", type=Path, required=True)
    parser.add_argument("--native-sha256", required=True, metavar="TRUSTED_NATIVE_SHA256")
    args = parser.parse_args()
    try:
        result = handoff(args.source, args.source_sha256, args.native_bin, args.native_sha256,
                         args.destination, journal=args.legacy_journal,
                         capture_pins=args.capture_pins, compaction=args.legacy_compaction_intent,
                         predecessor=args.legacy_compaction_predecessor)
    except (OSError, ValueError, KeyError, TypeError, RecursionError, OverflowError, subprocess.SubprocessError):
        print("queue handoff refused: trusted inputs or exclusive publication did not verify", file=sys.stderr)
        return 2
    sys.stdout.buffer.write(result)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
