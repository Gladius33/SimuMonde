#!/usr/bin/env python3
"""Read-only classification and verification of explicitly frozen historical files."""
import argparse
from pathlib import Path
import runpy

READER = Path(__file__).resolve().with_name("legacy-source-reader.py")


class QuietParser(argparse.ArgumentParser):
    def error(self, _message):
        self.exit(2, "legacy capture refused: invalid arguments\n")


def main():
    parser = QuietParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("--classify-legacy-source", action="store_true")
    parser.add_argument("--legacy-journal", type=Path)
    parser.add_argument("--legacy-compaction-intent", type=Path)
    parser.add_argument("--legacy-compaction-predecessor", type=Path)
    parser.add_argument("--expect-materialized", type=Path)
    pins = parser.add_mutually_exclusive_group()
    pins.add_argument("--emit-audit-pins", action="store_true")
    pins.add_argument("--expect-audit-pins", type=Path)
    args = parser.parse_args()
    settings = (
        args.legacy_journal, args.legacy_compaction_intent, args.legacy_compaction_predecessor,
        args.expect_materialized, args.expect_audit_pins,
    )

    if args.classify_legacy_source:
        if any(value is not None for value in settings) or args.emit_audit_pins:
            parser.error("classification cannot audit or replay")
    elif args.legacy_journal is None or (
        args.legacy_compaction_predecessor is not None and args.legacy_compaction_intent is None
    ):
        parser.error("audit requires an explicit journal and exact compaction evidence when selected")

    reader = runpy.run_path(str(READER))
    if args.classify_legacy_source:
        return reader["classify_historical"](args.source)
    return reader["audit_legacy_journal"](
        args.source, args.legacy_journal, args.legacy_compaction_intent,
        args.legacy_compaction_predecessor, args.expect_materialized,
        emit_pins=args.emit_audit_pins, pins_path=args.expect_audit_pins,
    )


if __name__ == "__main__":
    raise SystemExit(main())
