#!/usr/bin/env python3
"""Verify a frozen base and retained journal before reading the World clock cut."""

import argparse
from pathlib import Path
import runpy
import subprocess
import sys

HERE = Path(__file__).resolve().parent
SCHEMA = "simumonde-legacy-clock-lineage-v1"
SCOPE = "verified-frozen-pair-world-origin-and-fresh-neutral-clock-only"


class QuietParser(argparse.ArgumentParser):
    def error(self, _message):
        self.exit(2, "frozen clock lineage refused: invalid arguments\n")


def project(base, journal, pins):
    reader = runpy.run_path(str(HERE / "legacy-source-reader.py"))
    origin = runpy.run_path(str(HERE / "legacy-clock-origin.py"))
    observed = {}
    raw, records = reader["historical_source"](base, journal, evidence=observed)
    origin["require"](type(records) is int and records > 0, "frozen clock lineage requires a nonempty replay")
    reader["require_observed_pins"](pins, observed)
    return {
        "schema": SCHEMA,
        "scope": SCOPE,
        "frozen_pair": observed,
        "origin": origin["origin_from_bytes"](raw, reader),
    }


def main():
    parser = QuietParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("--capture-pins", type=Path, required=True)
    parser.add_argument("--legacy-journal", type=Path, required=True)
    args = parser.parse_args()
    try:
        result = project(args.source, args.legacy_journal, args.capture_pins)
        origin = runpy.run_path(str(HERE / "legacy-clock-origin.py"))
        sys.stdout.buffer.write(origin["canonical"](result))
    except (OSError, ValueError, KeyError, TypeError, RecursionError, subprocess.TimeoutExpired):
        parser.exit(2, "cannot verify an exact frozen clock lineage\n")


if __name__ == "__main__":
    main()
