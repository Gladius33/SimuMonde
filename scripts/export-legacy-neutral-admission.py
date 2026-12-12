#!/usr/bin/env python3
"""Project explicitly selected neutral admission geometry from a source or capture."""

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
MAP_HEADER = "SM-NEUTRAL-ADMISSION-MAP-V1"
LAYOUT = "v0.4.126-base"
VENUES = {"market": (830, 850, 190, 120, 5700), "clinic": (1290, 770, 190, 130, 2470)}
FULL_LAYOUT = "v0.4.126-base-full"
# Pinned geometry/default admission counts, not domain operations or state.
FULL_VENUES = {
    **VENUES,
    "farm": (420, 340, 200, 130, 2166),
    "homes": (1650, 280, 215, 150, 1612),
    "depot": (1790, 1180, 215, 125, 1791),
}

EAST_LAYOUT = "v0.4.126-east-full"
EAST_VENUES = {**FULL_VENUES, "market-east": (1800, 780, 190, 120, 5700)}
MAP_LAYOUTS = {LAYOUT: VENUES, FULL_LAYOUT: FULL_VENUES, EAST_LAYOUT: EAST_VENUES}

MAX_CAPACITY = 4096
MAX_AXIS = 1_000_000
MAX_TIME = 9_007_199_254_740_991
MAX_LIMIT = (1 << 32) - 1
MAX_PROJECTION = 256 * 1024
MAX_MAP_PROJECTION = 2 * 1024 * 1024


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


def selected_rows(document, field, selected):
    rows = document.get(field, [])
    if type(rows) is not list or len(rows) > len(selected):
        raise ValueError("unsupported rows outside the selected venues")
    result = {}
    for item in rows:
        if (type(item) is not list or len(item) != 2 or type(item[0]) is not str
                or item[0] not in selected or item[0] in result):
            raise ValueError("unsupported or duplicate row for the selected venues")
        result[item[0]] = item[1]
    return result


def verified_bytes(source, bare_sha, journal, capture_pins, compaction, predecessor, *, evidence_out=None):
    if bare_sha is None and (journal is None or capture_pins is None):
        raise ValueError("a frozen pair requires its exact sibling and trusted pins")
    if predecessor is not None and compaction is None:
        raise ValueError("the retained predecessor requires explicit compaction evidence")
    tools = runpy.run_path(str(READER))
    raw, _ = tools["captured_native_source"](
        source, journal, compaction, predecessor, base_pin=bare_sha, capture_pins=capture_pins,
        evidence_out=evidence_out,
    )
    return raw, tools


def export(source, expected_sha256, *, layout, place):
    """Emit canonical ASCII for one declared historical geometry, not a World save."""
    raw, tools = verified_bytes(source, expected_sha256, None, None, None, None)
    return project(raw, tools, layout=layout, place=place)


def export_capture(source, journal, capture_pins, *, layout, place,
                   compaction=None, predecessor=None):
    raw, tools = verified_bytes(source, None, journal, capture_pins, compaction, predecessor)
    return project(raw, tools, layout=layout, place=place)


def export_map(source, expected_sha256, *, layout, places, journal=None, capture_pins=None,
               compaction=None, predecessor=None, registry_manifest=False, evidence_out=None,
               freeze_effective_capacity=False):
    raw, tools = verified_bytes(source, expected_sha256, journal, capture_pins, compaction, predecessor,
                                evidence_out=evidence_out)
    projected = project_map(raw, tools, layout=layout, places=places,
                            freeze_effective_capacity=freeze_effective_capacity)
    if not registry_manifest:
        return projected
    return full_registry_manifest(layout)


def documented_state(raw, tools):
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
    if tools["neutral_projection_blockers"](document):
        raise ValueError("unsupported historical state cannot transfer into a neutral admission cut")
    if any(field in document for field in ("places", "occupancyPlaces", "layout", "layoutId")):
        raise ValueError("unsupported explicit geometry")
    now = time(document["time"])
    positions = [(axis(x), axis(y)) for x, y in zip(document["arrays"]["x"], document["arrays"]["y"])]
    return document, now, positions


def project_place(place, now, positions, overrides, queues, venues=VENUES):
    left, top, width, height, default = venues[place]
    active = overrides.get(place, default)
    if type(active) is not int or not 0 <= active <= MAX_LIMIT:
        raise ValueError("invalid active limit")
    queue = queues.get(place, [])
    if type(queue) is not list or len(queue) > len(positions) or (active == 0 and queue):
        raise ValueError("invalid neutral venue waiting population")
    seen, waiting = set(), []
    for entry in queue:
        if type(entry) is not list or len(entry) not in (2, 3):
            raise ValueError("invalid neutral venue waiting entry")
        slot = entry[0]
        if type(slot) is not int or not 0 <= slot < len(positions) or slot in seen:
            raise ValueError("invalid or duplicate waiting slot")
        x, y = positions[slot]
        if left <= x <= left + width and top <= y <= top + height:
            raise ValueError("a waiting slot is already inside the venue")
        first = time(entry[1])
        last = first if len(entry) == 2 else time(entry[2])
        if not first <= last <= now:
            raise ValueError("invalid waiting chronology")
        seen.add(slot)
        waiting.append(f"{slot}\t{decimal(first)}\t{decimal(last)}")
    geometry = f"{left}\t{top}\t{width}\t{height}\t{default}\t{active}"
    return geometry, waiting


def residents(positions):
    return [f"resident\t{slot}\t{decimal(x)}\t{decimal(y)}"
            for slot, (x, y) in enumerate(positions)]


def bounded_ascii(lines, limit):
    projection = ("\n".join(lines) + "\n").encode("ascii")
    if len(projection) > limit:
        raise ValueError("projection exceeds native intake limit")
    return projection


def suspended_places(document):
    # Read only v3 flags that affect the frozen admission capacity.
    fields = (("centralSuspended", "market"), ("eastSuspended", "market-east"))
    if any(type(document.get(flag, False)) is not bool for flag, _ in fields):
        raise ValueError("invalid historical admission suspension")
    return {place for flag, place in fields if document.get(flag, False)}


def project(raw, tools, *, layout, place):
    if layout != LAYOUT or place not in VENUES:
        raise ValueError("unsupported layout or venue")
    document, now, positions = documented_state(raw, tools)
    if suspended_places(document):
        raise ValueError("frozen domain suspension requires a complete map review")
    overrides = selected_rows(document, "capacityOverrides", (place,))
    queues = selected_rows(document, "admissionWaiting", (place,))
    geometry, waiting = project_place(place, now, positions, overrides, queues)
    lines = [HEADER, f"venue\t{geometry}\t{decimal(now)}", *residents(positions)]
    lines.extend(f"wait\t{row}" for row in waiting)
    return bounded_ascii(lines, MAX_PROJECTION)


def project_map(raw, tools, *, layout, places, freeze_effective_capacity=False):
    venues = MAP_LAYOUTS.get(layout)
    if venues is None or len(places) != len(venues) or set(places) != set(venues):
        raise ValueError("explicitly select the complete declared venue set with no duplicates")
    document, now, positions = documented_state(raw, tools)
    extra = document.get("extraMarketAccounts", [])
    east = (type(extra) is list and len(extra) == 1 and type(extra[0]) is dict
            and extra[0].get("id") == "market-east")
    if (layout == EAST_LAYOUT and not east) or (layout != EAST_LAYOUT and extra != []):
        raise ValueError("the historical regional identity does not match the admission layout")
    suspended = suspended_places(document)
    if freeze_effective_capacity:
        if layout not in (FULL_LAYOUT, EAST_LAYOUT) or not suspended or not suspended <= venues.keys():
            raise ValueError("closure projection requires a full map with known suspended venues")
    elif suspended:
        raise ValueError("suspended historical domain state is outside neutral admission")
    ordered = tuple(venues)
    overrides = selected_rows(document, "capacityOverrides", ordered)
    queues = selected_rows(document, "admissionWaiting", ordered)
    for name in suspended:
        if name in overrides and (type(overrides[name]) is not int or not 0 <= overrides[name] <= MAX_LIMIT):
            raise ValueError("invalid recorded capacity behind a suspended venue")
        # Transfer only the archived effective admission cap. There is
        # deliberately no model here for economic suspension or reopening.
        overrides[name] = 0
    lines, waiting = [MAP_HEADER, f"time\t{decimal(now)}"], []
    for identifier, name in enumerate(ordered):
        geometry, rows = project_place(name, now, positions, overrides, queues, venues)
        lines.append(f"place\t{identifier}\t{geometry}")
        waiting.extend(f"wait\t{identifier}\t{row}" for row in rows)
    return bounded_ascii([*lines, *residents(positions), *waiting], MAX_MAP_PROJECTION)


def full_registry_manifest(layout=FULL_LAYOUT):
    if layout not in (FULL_LAYOUT, EAST_LAYOUT):
        raise ValueError("the complete declared profile is required for a geometry registry")
    records = {name: (*geometry[:4], ("metered", slot, geometry[4]))
               for slot, (name, geometry) in enumerate(MAP_LAYOUTS[layout].items())}
    records["park"] = (950, 265, 205, 160, ("unmetered",))
    lines = ["SM-NEUTRAL-PLACE-REGISTRY-V1", "bounds\t2400\t1600"]
    for name in sorted(records):
        x,y,w,h,admission = records[name]
        lines.append("\t".join(map(str,("place",name,name,x,y,w,h,*admission))))
    return bounded_ascii(lines, 16384)


def main():
    parser = QuietParser(description=__doc__)
    parser.add_argument("source", type=Path)
    trust = parser.add_mutually_exclusive_group(required=True)
    trust.add_argument("--require-base-sha256", metavar="TRUSTED_SHA256")
    trust.add_argument("--require-capture-pins", type=Path, metavar="TRUSTED_PINS")
    parser.add_argument("--legacy-journal", type=Path, metavar="BASE.journal")
    parser.add_argument("--legacy-compaction-intent", type=Path, metavar="BASE.compact")
    parser.add_argument("--legacy-compaction-predecessor", type=Path, metavar="COPIED_BASE")
    parser.add_argument("--known-layout", choices=MAP_LAYOUTS, required=True)
    profile = parser.add_mutually_exclusive_group(required=True)
    profile.add_argument("--place", choices=VENUES)
    profile.add_argument("--map-place", choices=EAST_VENUES, action="append")
    parser.add_argument("--freeze-effective-capacity", action="store_true",
                        help="project only the effective closure of explicitly suspended venues")
    parser.add_argument("--emit-registry-manifest", action="store_true",
                        help="emit frozen geometry after verifying the same full regional cut")
    args = parser.parse_args()
    try:
        if args.freeze_effective_capacity and (
                args.map_place is None or args.emit_registry_manifest):
            raise ValueError("effective capacity is available only in the full admission projection")
        if args.emit_registry_manifest and args.map_place is None:
            raise ValueError("a registry requires the complete neutral map profile")
        selection = dict(layout=args.known_layout, place=args.place)
        if args.map_place is not None:
            projection = export_map(
                args.source, args.require_base_sha256, layout=args.known_layout,
                places=args.map_place, journal=args.legacy_journal,
                capture_pins=args.require_capture_pins, compaction=args.legacy_compaction_intent,
                predecessor=args.legacy_compaction_predecessor,
                registry_manifest=args.emit_registry_manifest,
                freeze_effective_capacity=args.freeze_effective_capacity,
            )
        elif args.require_base_sha256 is not None:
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
