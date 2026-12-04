#!/usr/bin/env python3
"""Read one pinned frozen v0.4.126 World v3 and emit only a game-queue projection."""

import argparse
import json
import math
from pathlib import Path
import runpy
import sys

IMPORTER = Path(__file__).resolve().with_name("import-legacy-economy.py")
HEADER = "SM-LEGACY-GAME-QUEUE-V1"
COUNTED_HEADER = "SM-LEGACY-GAME-QUEUE-V2"
MAX_CAPACITY = 4096
MAX_SAFE = 9_007_199_254_740_991
MAX_CLOCK = MAX_SAFE / 4


class QuietParser(argparse.ArgumentParser):
    def error(self, _message):
        self.exit(2, "game queue export refused: invalid arguments\n")


def json_integer(token):
    # The standard decoder turns JSON -0 into int(0), erasing its sign.
    # Preserve it so the selected time, slot and tick fields can refuse it.
    return -0.0 if token == "-0" else int(token)


def clock(value):
    if (type(value) not in (int, float) or not 0 <= value <= MAX_CLOCK
            or math.copysign(1.0, value) < 0):
        raise ValueError("outside game queue clock bounds")
    return float(value)


def clock_text(value):
    # Integral clocks use one decimal spelling; shortest round-trip
    # representation for fractional values preserves exact f64 bits.
    return str(int(value)) if value.is_integer() else repr(value)


def export(source, expected_sha256, *, include_count=False):
    tools = runpy.run_path(str(IMPORTER))
    raw, _ = tools["captured_native_source"](
        source, None, None, None, base_pin=expected_sha256,
    )
    return project(raw, tools, include_count=include_count)


def export_capture(source, journal, capture_pins, *, include_count=False,
                   compaction=None, predecessor=None):
    """Project one frozen capture using only explicitly provided evidence."""
    if journal is None or capture_pins is None:
        raise ValueError("the verified frozen pair requires its exact sibling and trusted pins")
    if predecessor is not None and compaction is None:
        raise ValueError("the retained predecessor requires explicit compaction evidence")
    tools = runpy.run_path(str(IMPORTER))
    raw, _ = tools["captured_native_source"](
        source, journal, compaction, predecessor, capture_pins=capture_pins,
    )
    return project(raw, tools, include_count=include_count)


def project(raw, tools, *, include_count):
    document = json.loads(raw.decode("utf-8"), parse_int=json_integer,
                          object_pairs_hook=tools["unique_object"],
                          parse_constant=tools["nonstandard_constant"])
    if type(document) is not dict or type(document.get("v")) is not int or document["v"] != 3:
        raise ValueError("expected frozen World v3")
    capacity = document["capacity"]
    if type(capacity) is not int or not 1 <= capacity <= MAX_CAPACITY:
        raise ValueError("outside game queue population bounds")
    if tools["known_world_shape"](document, 3):
        raise ValueError("retained historical command receipts")
    now = clock(document["time"])
    tick = document["tickCount"]
    if type(tick) is not int or not 0 <= tick <= MAX_SAFE:
        raise ValueError("outside game queue tick bounds")

    pending = document.get("serviceWaiting", [])
    if type(pending) is not list or len(pending) > capacity:
        raise ValueError("outside game queue size bounds")
    waiting = {}
    for entry in pending:
        if type(entry) is not list or len(entry) != 2:
            raise ValueError("invalid waiting entry")
        key, raw_since = entry
        if type(key) is not int or not 0 <= key < 2 * capacity or key % 2:
            raise ValueError("foreign or invalid game queue slot")
        since = clock(raw_since)
        slot = key // 2
        if slot in waiting or since > now:
            raise ValueError("duplicated or future game queue entry")
        waiting[slot] = since

    metadata = f"{capacity}\t{clock_text(now)}\t{tick}"
    if include_count:
        metadata += f"\t{len(waiting)}"
    lines = [COUNTED_HEADER if include_count else HEADER, metadata]
    lines.extend(f"{slot}\t{clock_text(since)}" for slot, since in sorted(waiting.items()))
    return ("\n".join(lines) + "\n").encode("ascii")


def main():
    parser = QuietParser(description=__doc__)
    parser.add_argument("source", type=Path)
    pins = parser.add_mutually_exclusive_group(required=True)
    pins.add_argument("--require-base-sha256", metavar="TRUSTED_SHA256")
    pins.add_argument("--require-capture-pins", type=Path, metavar="TRUSTED_PINS")
    parser.add_argument("--legacy-journal", type=Path, metavar="BASE.journal",
                        help="verify the exact sibling of a frozen v0.4.126 base")
    parser.add_argument("--legacy-compaction-intent", type=Path, metavar="BASE.compact",
                        help="verify explicitly selected pending compaction evidence")
    parser.add_argument("--legacy-compaction-predecessor", type=Path, metavar="COPIED_BASE",
                        help="verify a published successor against its retained predecessor")
    parser.add_argument("--include-count", action="store_true",
                        help="emit V2 with the exact number of waiting rows")
    args = parser.parse_args()
    if (args.legacy_journal is None) != (args.require_capture_pins is None):
        parser.error("journal and capture pins must be supplied together")
    if args.legacy_compaction_intent is not None and args.legacy_journal is None:
        parser.error("compaction evidence requires a paired capture")
    if args.legacy_compaction_predecessor is not None and args.legacy_compaction_intent is None:
        parser.error("the retained predecessor requires explicit compaction evidence")
    try:
        if args.require_base_sha256 is not None:
            projection = export(args.source, args.require_base_sha256, include_count=args.include_count)
        else:
            projection = export_capture(args.source, args.legacy_journal, args.require_capture_pins,
                                        include_count=args.include_count,
                                        compaction=args.legacy_compaction_intent,
                                        predecessor=args.legacy_compaction_predecessor)
    except (OSError, ValueError, KeyError, TypeError, RecursionError, OverflowError):
        print("game queue export refused: source or trusted pin did not verify for this scope", file=sys.stderr)
        return 2
    sys.stdout.buffer.write(projection)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
