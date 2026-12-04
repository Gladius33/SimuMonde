#!/usr/bin/env python3
"""Read a pinned frozen v3 save or capture and extract one explicitly selected neutral venue."""

import argparse
import json
import math
from pathlib import Path
import runpy
import struct
import subprocess
import sys

READER = Path(__file__).resolve().with_name("legacy-source-reader.py")
HEADER = "SM-NEUTRAL-ADMISSION-V1"
LAYOUT = "v0.4.126-base"
VENUES = {"market": (830, 850, 190, 120, 5700), "clinic": (1290, 770, 190, 130, 2470)}
MAX_CAPACITY = 4096
MAX_AXIS = 1_000_000
MAX_TIME = 9_007_199_254_740_991
MAX_LIMIT = (1 << 32) - 1
MAX_PROJECTION = 256 * 1024


class QuietParser(argparse.ArgumentParser):
    def error(self, _message):
        self.exit(2, "neutral admission export refused: invalid arguments\n")


def json_integer(token):
    # Keep lexical -0 visible at the projected coordinate and clock boundary.
    return -0.0 if token == "-0" else int(token)


def precise_number(value, left, right):
    if (type(value) not in (int, float) or not left <= value <= right
            or (value == 0 and math.copysign(1.0, value) < 0)):
        raise ValueError("outside supported neutral admission numeric domain")
    return float(value)


def axis(value):
    number = precise_number(value, -MAX_AXIS, MAX_AXIS)
    if struct.unpack("<f", struct.pack("<f", number))[0] != number:
        raise ValueError("legacy position was not a lossless f32 coordinate")
    return number


def time(value):
    return precise_number(value, 0, MAX_TIME)


def decimal(value):
    return str(int(value)) if value.is_integer() else repr(value)


def selected_rows(document, field, place):
    rows = document.get(field, [])
    if type(rows) is not list or len(rows) > 1:
        raise ValueError("unsupported rows outside the selected venue")
    if not rows:
        return None
    item = rows[0]
    if type(item) is not list or len(item) != 2 or item[0] != place:
        raise ValueError("unsupported rows outside the selected venue")
    return item


def export(source, expected_sha256, *, layout, place):
    """Emit canonical ASCII for one declared historical geometry, not a World save."""
    tools = runpy.run_path(str(READER))
    if not tools["digest"](expected_sha256):
        raise ValueError("expected trusted bare checkpoint SHA-256")
    raw, _ = tools["captured_native_source"](
        source, None, None, None, base_pin=expected_sha256,
    )
    return project(raw, tools, layout=layout, place=place)


def export_capture(source, journal, capture_pins, *, layout, place,
                   compaction=None, predecessor=None):
    if journal is None or capture_pins is None:
        raise ValueError("the verified frozen pair requires its exact sibling and trusted pins")
    if predecessor is not None and compaction is None:
        raise ValueError("the retained predecessor requires explicit compaction evidence")
    tools = runpy.run_path(str(READER))
    raw, _ = tools["captured_native_source"](
        source, journal, compaction, predecessor, capture_pins=capture_pins,
    )
    return project(raw, tools, layout=layout, place=place)


def project(raw, tools, *, layout, place):
    if layout != LAYOUT or place not in VENUES:
        raise ValueError("unsupported layout or venue")
    document = json.loads(raw.decode("utf-8"), parse_int=json_integer,
                          object_pairs_hook=tools["unique_object"],
                          parse_constant=tools["nonstandard_constant"])
    if type(document) is not dict or type(document.get("v")) is not int or document["v"] != 3:
        raise ValueError("expected frozen World v3")
    capacity = document["capacity"]
    if type(capacity) is not int or not 1 <= capacity <= MAX_CAPACITY:
        raise ValueError("outside neutral admission population bounds")
    if tools["known_world_shape"](document, 3):
        raise ValueError("retained historical command receipts")
    # Archived World stores no venue geometry on disk. Disallow recognizable
    # alternate geometry definitions instead of interpreting them as the base.
    if any(field in document for field in ("places", "occupancyPlaces", "layout", "layoutId")):
        raise ValueError("unsupported explicit geometry")

    left, top, width, height, default = VENUES[place]
    now = time(document["time"])
    override = selected_rows(document, "capacityOverrides", place)
    active = default if override is None else override[1]
    if type(active) is not int or not 0 <= active <= MAX_LIMIT:
        raise ValueError("invalid active limit")

    selected_waiting = selected_rows(document, "admissionWaiting", place)
    queue = [] if selected_waiting is None else selected_waiting[1]
    if type(queue) is not list or len(queue) > capacity or (active == 0 and queue):
        raise ValueError("invalid neutral venue waiting population")
    positions = [(axis(x), axis(y)) for x, y in zip(document["arrays"]["x"], document["arrays"]["y"])]
    lines = [HEADER, f"venue\t{left}\t{top}\t{width}\t{height}\t{default}\t{active}\t{decimal(now)}"]
    lines.extend(f"resident\t{slot}\t{decimal(x)}\t{decimal(y)}"
                 for slot, (x, y) in enumerate(positions))

    seen = set()
    for entry in queue:
        if type(entry) is not list or len(entry) not in (2, 3):
            raise ValueError("invalid neutral venue waiting entry")
        slot = entry[0]
        if type(slot) is not int or not 0 <= slot < capacity or slot in seen:
            raise ValueError("invalid or duplicate waiting slot")
        x, y = positions[slot]
        if left <= x <= left + width and top <= y <= top + height:
            raise ValueError("a waiting slot is already inside the venue")
        first = time(entry[1])
        last = first if len(entry) == 2 else time(entry[2])
        if not first <= last <= now:
            raise ValueError("invalid waiting chronology")
        seen.add(slot)
        lines.append(f"wait\t{slot}\t{decimal(first)}\t{decimal(last)}")

    projection = ("\n".join(lines) + "\n").encode("ascii")
    if len(projection) > MAX_PROJECTION:
        raise ValueError("projection exceeds native intake limit")
    return projection


def main():
    parser = QuietParser(description=__doc__)
    parser.add_argument("source", type=Path)
    trust = parser.add_mutually_exclusive_group(required=True)
    trust.add_argument("--require-base-sha256", metavar="TRUSTED_SHA256")
    trust.add_argument("--require-capture-pins", type=Path, metavar="TRUSTED_PINS")
    parser.add_argument("--legacy-journal", type=Path, metavar="BASE.journal")
    parser.add_argument("--legacy-compaction-intent", type=Path, metavar="BASE.compact")
    parser.add_argument("--legacy-compaction-predecessor", type=Path, metavar="COPIED_BASE")
    parser.add_argument("--known-layout", choices=(LAYOUT,), required=True)
    parser.add_argument("--place", choices=VENUES, required=True)
    args = parser.parse_args()
    try:
        selection = dict(layout=args.known_layout, place=args.place)
        if args.require_base_sha256 is not None:
            if any(path is not None for path in (args.legacy_journal,
                                                args.legacy_compaction_intent,
                                                args.legacy_compaction_predecessor)):
                raise ValueError("bare mode must not be mixed with capture evidence")
            projection = export(args.source, args.require_base_sha256, **selection)
        else:
            projection = export_capture(
                args.source, args.legacy_journal, args.require_capture_pins,
                compaction=args.legacy_compaction_intent,
                predecessor=args.legacy_compaction_predecessor, **selection,
            )
    except (OSError, ValueError, KeyError, TypeError, RecursionError, OverflowError, subprocess.SubprocessError):
        print("neutral admission export refused: source or trusted pin did not verify for this scope",
              file=sys.stderr)
        return 2
    sys.stdout.buffer.write(projection)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
