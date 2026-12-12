#!/usr/bin/env python3
"""Read the legacy source envelope without loading an economy importer or a native engine."""
import argparse
import json
from pathlib import Path
import runpy

READER = runpy.run_path(str(Path(__file__).resolve().with_name("legacy-source-reader.py")))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("--browser-slot-value", action="store_true")
    args = parser.parse_args()
    code, report = READER["historical_classification"](args.source, args.browser_slot_value)
    print(json.dumps(report, sort_keys=True, ensure_ascii=True, separators=(",", ":")))
    return code


if __name__ == "__main__":
    raise SystemExit(main())
