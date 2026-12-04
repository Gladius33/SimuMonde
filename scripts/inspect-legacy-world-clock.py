#!/usr/bin/env python3
"""Read only clock metadata from one frozen archived World v1/v2/v3 JSON.

Use a regular frozen bare base or an explicitly pinned frozen v3 journal
pair. Pending compaction is refused. This is a bounded projection, not permission
to migrate, evidence of full World validity, or any native continuation.
"""

import argparse
import json
from pathlib import Path
import runpy
import subprocess

HERE = Path(__file__).resolve().parent


def inspect(path, *, base_pin=None, journal=None, capture_pins=None):
    if (journal is None) != (capture_pins is None):
        raise ValueError("frozen journal inspection requires both explicit inputs")
    importer = runpy.run_path(str(HERE / "import-legacy-economy.py"))
    raw, _ = importer["captured_native_source"](
        path, journal, None, None, base_pin=base_pin, capture_pins=capture_pins,
    )
    document = importer["parse_save"](raw)
    version = document.get("v")
    if type(version) is not int or version not in (1, 2, 3):
        raise ValueError("unrecognized historical World JSON version")
    if journal is not None and version != 3:
        raise ValueError("the archived journal decoder is only supported for World v3")
    importer["known_world_shape"](document, version)
    ticks = importer["uint"](document["tickCount"], "tickCount")
    time = document["time"]  # Historical clock coordinate in simulated seconds.
    if not 0 <= time <= importer["MAX_SAFE"]:
        raise ValueError("time exceeds the clock metadata range")
    speed = document.get("speed", 1)
    if type(speed) not in (int, float) or not 0.25 <= speed <= 8:
        raise ValueError("invalid explicit speed")
    paused = document.get("paused", False)
    if type(paused) is not bool:
        raise ValueError("invalid explicit pause flag")
    return {
        "schema": "simumonde-legacy-world-clock-v1",
        "scope": "metadata-only",
        "version": version,
        "tickCount": ticks,
        "time": time,
        "speed": speed,
        "paused": paused,
        "defaulted": [name for name in ("speed", "paused") if name not in document],
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("base", type=Path, help="frozen published World JSON")
    pins = parser.add_mutually_exclusive_group()
    pins.add_argument("--require-base-sha256", metavar="TRUSTED_SHA256",
                      help="require the exact privately trusted SHA-256 of the complete bare source")
    pins.add_argument("--require-capture-pins", type=Path, metavar="TRUSTED_PINS",
                      help="verify the frozen pair against a previously retained private audit pin file")
    parser.add_argument("--legacy-journal", type=Path, metavar="BASE.journal",
                        help="exact sibling of a frozen v3 base, required with --require-capture-pins")
    args = parser.parse_args()
    try:
        report = inspect(args.base, base_pin=args.require_base_sha256,
                         journal=args.legacy_journal, capture_pins=args.require_capture_pins)
    except (OSError, ValueError, KeyError, TypeError, RecursionError, subprocess.TimeoutExpired):
        # Do not echo a local path, malformed input, or another owner's data.
        parser.exit(2, "cannot inspect a supported frozen legacy World clock\n")
    print(json.dumps(report, sort_keys=True, separators=(",", ":"), allow_nan=False))


if __name__ == "__main__":
    main()
