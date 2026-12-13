#!/usr/bin/env python3
"""Project and optionally publish one pinned navigation cut, never a full World."""
import argparse
import json
from pathlib import Path
import runpy
import subprocess
import sys

HERE = Path(__file__).resolve().parent
PLACES = ("farm", "clinic", "market", "homes", "depot")
LAYOUTS = {"v0.4.126-base": ("base", PLACES), "v0.4.126-east": ("east", PLACES + ("market-east",))}
ROAD_NODES = 14
HEADER = "SM-LEGACY-NAVIGATION-V1"
MAX_INPUT = 2 * 1024 * 1024
MAX_V3_POPULATION = 2048
MAX_EARLY_POPULATION = 1024


class QuietParser(argparse.ArgumentParser):
    def error(self, _message):
        self.exit(2, "navigation handoff refused: invalid arguments\n")


def bounded_int(value, low, high):
    if type(value) is not int or not low <= value <= high:
        raise ValueError("outside supported integral navigation range")
    return value


def layout_projection(document, selected):
    if selected not in LAYOUTS:
        raise ValueError("unrecognized declared geometry")
    label, places = LAYOUTS[selected]
    extra = document.get("extraMarketAccounts", [])
    if type(extra) is not list:
        raise ValueError("unknown historical regional roster")
    if label == "base" and extra:
        raise ValueError("historical east extension supplied for the base geometry")
    if label == "east" and not (len(extra) == 1 and type(extra[0]) is dict and extra[0].get("id") == "market-east"):
        raise ValueError("the explicitly declared east geometry requires its known historical marker")
    # Read only the identity marker, never transfer balances or service state.
    return label, places


def route_free_arrays(document, reader, version, *, reader_motion=False,
                      reader_road_cut=False, reader_road_admission_cut=False):
    """Project eligible old reader state without inferring any pending route."""
    if reader["stationary_early_navigation_blockers"](
            document, version, reader_motion=reader_motion, reader_road_cut=reader_road_cut,
            reader_road_admission_cut=reader_road_admission_cut):
        raise ValueError("outside the stationary early-navigation profile")
    arrays = document["arrays"]
    count = document["capacity"]
    projected = dict(arrays, routeCount=[0] * count, routeCursor=[0] * count,
                     routeNodes=[0] * (12 * count), workSeconds=[0] * count)
    if version == 1:
        projected["lastUpdate"] = [document["time"]] * count
    return projected


def project(source, bare_sha, journal, capture_pins, compaction, predecessor, *, layout, evidence_out=None, early_version=None, reader_motion=False, reader_road_cut=False, reader_road_admission_cut=False,
            freeze_effective_capacity=False, frozen_limits_out=None):
    if (reader_motion or reader_road_cut or reader_road_admission_cut) and early_version != 2:
        raise ValueError("the motion profile requires v2")
    if early_version is not None and (layout != "v0.4.126-base" or bare_sha is None
            or any(value is not None for value in (journal, capture_pins, compaction, predecessor))):
        raise ValueError("early navigation is limited to a separately pinned bare base save")
    helpers = runpy.run_path(str(HERE / "export-legacy-neutral-admission.py"))
    raw, reader = helpers["verified_bytes"](source, bare_sha, journal, capture_pins, compaction, predecessor,
                                            evidence_out=evidence_out)
    parsed = json.loads(raw.decode("utf-8"), object_pairs_hook=reader["unique_object"],
                        parse_int=helpers["json_integer"], parse_constant=reader["nonstandard_constant"])
    if type(parsed) is not dict or type(parsed.get("v")) is not int or parsed["v"] != (early_version or 3):
        raise ValueError("source version does not match the selected navigation profile")
    if reader["neutral_projection_blockers"](parsed):
        raise ValueError("unsupported historical state cannot transfer into the neutral navigation cut")
    label, places = layout_projection(parsed, layout)
    suspended = helpers["suspended_places"](parsed)
    if frozen_limits_out is not None and (
            type(frozen_limits_out) is not dict or frozen_limits_out or not freeze_effective_capacity):
        raise ValueError("invalid joint closure report")
    if freeze_effective_capacity:
        if early_version is not None or not suspended or not suspended <= set(places):
            raise ValueError("the joint closure profile requires a known frozen suspension")
    elif suspended:
        raise ValueError("suspended historical domain state is outside neutral navigation")
    if any(key in parsed for key in ("places", "occupancyPlaces", "layout", "layoutId")):
        raise ValueError("layout effects not supported by this projection")
    n = bounded_int(parsed["capacity"], 1, MAX_V3_POPULATION if early_version is None else MAX_EARLY_POPULATION)
    if early_version is None and reader["known_world_shape"](parsed, 3):
        raise ValueError("historical command receipts are not transferable")
    axes, precise, decimal = (helpers[key] for key in ("axis", "precise_number", "decimal"))
    max_safe = reader["MAX_SAFE"]
    now = precise(parsed["time"], 28_800, max_safe)
    tick = bounded_int(parsed["tickCount"], 0, max_safe)
    seed = bounded_int(parsed["seed"], 0, (1 << 32) - 1)
    paused = parsed.get("paused", False)
    speed = parsed.get("speed", 1)
    weather = parsed.get("weather", "clair")
    if (type(paused) is not bool or type(speed) not in (int, float) or not 0.25 <= speed <= 8
            or weather not in ("clair", "nuageux", "pluie")):
        raise ValueError("unsupported explicit historical controls")
    ox, oy = [decimal(precise(parsed[k], 0, max_axis)) for k, max_axis in (("playerX", 2400), ("playerY", 1600))]
    lines = [HEADER, f"cut\t{label}\t{n}\t{seed}\t{decimal(now)}\t{tick}\t{int(paused)}\t{decimal(float(speed))}\t{weather}\t{ox}\t{oy}"]
    arrays = parsed["arrays"] if early_version is None else route_free_arrays(
        parsed, reader, early_version, reader_motion=reader_motion, reader_road_cut=reader_road_cut,
        reader_road_admission_cut=reader_road_admission_cut)
    for index in range(n):
        resident = bounded_int(arrays["agentIds"][index], index + 1, index + 1)
        coords = [decimal(precise(axes(arrays[k][index]), 0, ceiling))
                  for k, ceiling in (("x", 2400), ("y", 1600), ("goalX", 2400), ("goalY", 1600))]
        last = decimal(precise(arrays["lastUpdate"][index], 0, now))
        moving = bounded_int(arrays["state"][index], 0, 1)
        count = bounded_int(arrays["routeCount"][index], 0, 255)
        cursor = bounded_int(arrays["routeCursor"][index], 0, 12)
        nodes = [bounded_int(value, 0, 255) for value in arrays["routeNodes"][index * 12:(index + 1) * 12]]
        if ((count == 255 and cursor != 0) or (count != 255 and (count > 12 or cursor > count
                or any(node >= ROAD_NODES for node in nodes[:count])))):
            raise ValueError("unsupported cursor or count in route")
        lines.append("\t".join(map(str, ["resident", resident, *coords, last, moving, count, cursor, *nodes])))
    pairs = reader["navigation_closure_pairs"](parsed.get("closedRoads", []))
    lines.extend(f"closed\t{a}\t{b}" for a, b in pairs)
    limits = helpers["selected_rows"](parsed, "capacityOverrides", places)
    queues = helpers["selected_rows"](parsed, "admissionWaiting", places)
    for name in suspended:
        if name in limits:
            bounded_int(limits[name], 0, (1 << 32) - 1)
        limits[name] = 0
    lines.extend(f"limit\t{name}\t{bounded_int(limits[name], 0, (1 << 32) - 1)}"
                 for name in places if name in limits)
    for name in places:
        rows = queues.get(name, [])
        if type(rows) is not list or len(rows) > n or (limits.get(name) == 0 and rows):
            raise ValueError("invalid FIFO population")
        seen = set()
        for row in rows:
            if type(row) is not list or len(row) not in (2, 3):
                raise ValueError("invalid FIFO entry")
            slot = bounded_int(row[0], 0, n - 1)
            first = precise(row[1], 0, now)
            last = first if len(row) == 2 else precise(row[2], first, now)
            if slot in seen:
                raise ValueError("repeated waiting resident")
            seen.add(slot)
            lines.append(f"wait\t{name}\t{slot}\t{decimal(first)}\t{decimal(last)}")
    projection = helpers["bounded_ascii"](lines, MAX_INPUT)
    if frozen_limits_out is not None:
        frozen_limits_out.update({name: 0 for name in sorted(suspended)})
    return projection


def travel_values(resident, elapsed_csv):
    if (not resident or not elapsed_csv or len(resident) > 4 or len(elapsed_csv) > 319):
        raise ValueError("bounded resident ID and elapsed inputs required")
    elapsed = tuple(int(part) for part in elapsed_csv.split(","))
    selected = int(resident)
    if str(selected) != resident or ",".join(map(str, elapsed)) != elapsed_csv:
        raise ValueError("travel inputs must be canonical")
    return selected, elapsed


def main():
    parser = QuietParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("--known-layout", choices=LAYOUTS, required=True)
    early = parser.add_mutually_exclusive_group()
    early.add_argument("--early-route-free-version", type=int, choices=(1, 2))
    early.add_argument("--early-v2-reader-motion", action="store_true")
    early.add_argument("--early-v2-reader-road-cut", action="store_true")
    early.add_argument("--early-v2-reader-road-admission-cut", action="store_true")
    evidence = parser.add_mutually_exclusive_group(required=True)
    evidence.add_argument("--source-sha256")
    evidence.add_argument("--capture-pins", type=Path)
    parser.add_argument("--legacy-journal", type=Path)
    parser.add_argument("--legacy-compaction-intent", type=Path)
    parser.add_argument("--legacy-compaction-predecessor", type=Path)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--publish", type=Path)
    mode.add_argument("--preflight", action="store_true")
    mode.add_argument("--preflight-exact-source", action="store_true",
                      help="bind the reviewed plan to the verified original source and any journal")
    mode.add_argument("--verify-existing", type=Path,
                      help="verify an existing, unchanged seed without publishing or advancing it")
    mode.add_argument("--preview-travel", action="store_true",
                      help="preview a pinned reviewed historical cut without publishing")
    mode.add_argument("--review-travel", action="store_true",
                      help="bind a travel preview to its source, binary and elapsed sequence")
    mode.add_argument("--verify-travel", type=Path,
                      help="verify a published checkpoint against an approved travel review")
    parser.add_argument("--expect-travel-review-sha256")
    parser.add_argument("--resident-id")
    parser.add_argument("--elapsed-ms")
    parser.add_argument("--native-bin", type=Path)
    parser.add_argument("--native-sha256")
    expectations = parser.add_mutually_exclusive_group()
    expectations.add_argument("--expect-plan-sha256")
    expectations.add_argument("--expect-source-plan-sha256")
    args = parser.parse_args()
    try:
        early_version = 2 if (args.early_v2_reader_motion or args.early_v2_reader_road_cut
                              or args.early_v2_reader_road_admission_cut) else args.early_route_free_version
        expected = args.expect_source_plan_sha256 if args.expect_source_plan_sha256 is not None else args.expect_plan_sha256
        travel = args.preview_travel or args.review_travel or args.verify_travel is not None
        if (args.expect_travel_review_sha256 is not None) != (args.verify_travel is not None):
            raise ValueError("exact travel approval is required only for verification")
        have_travel_args = args.resident_id is not None or args.elapsed_ms is not None
        if travel != have_travel_args or (travel and args.expect_source_plan_sha256 is None):
            raise ValueError("travel requires a resident, explicit elapsed inputs and reviewed source plan")
        if expected is not None and not travel and args.publish is None and args.verify_existing is None:
            raise ValueError("an expected navigation plan requires publication or verification")
        if early_version is not None and not (args.preflight_exact_source or (
                args.expect_source_plan_sha256 is not None and (args.publish is not None or args.verify_existing is not None or travel))):
            raise ValueError("an early navigation cut requires an explicitly approved exact-source plan")
        native_options = (args.native_bin is not None, args.native_sha256 is not None)
        preflight = args.preflight or args.preflight_exact_source
        need_native = preflight or travel or args.publish is not None or args.verify_existing is not None
        source_evidence = {} if args.preflight_exact_source or args.expect_source_plan_sha256 is not None else None
        if native_options != (need_native, need_native):
            raise ValueError("native preflight and publication require an exact executable pin")
        output = project(args.source, args.source_sha256, args.legacy_journal, args.capture_pins,
                         args.legacy_compaction_intent, args.legacy_compaction_predecessor,
                         layout=args.known_layout, evidence_out=source_evidence,
                         early_version=early_version, reader_motion=args.early_v2_reader_motion,
                         reader_road_cut=args.early_v2_reader_road_cut,
                         reader_road_admission_cut=args.early_v2_reader_road_admission_cut)
        if need_native:
            publication = runpy.run_path(str(HERE / "pinned-native-publication.py"))
            profile = f"legacy-{LAYOUTS[args.known_layout][0]}-navigation-cut"
            if args.early_v2_reader_road_admission_cut:
                source_evidence["closed_roads_and_admission_from_v2_reader"] = True
            elif args.early_v2_reader_road_cut:
                source_evidence["closed_roads_from_v2_reader"] = True
            elif args.early_v2_reader_motion:
                source_evidence["motion_from_v2_reader"] = True
            elif early_version is not None:
                source_evidence["stationary_early_world_version"] = early_version
            if travel:
                resident, elapsed = travel_values(args.resident_id, args.elapsed_ms)
                binding = dict(profile=profile, plan_sha=expected, source_evidence=source_evidence,
                               resident=resident, elapsed=elapsed)
                if args.verify_travel is not None:
                    output = publication["verify_reviewed_navigation_travel"](
                        output, args.native_bin, args.native_sha256, args.verify_travel,
                        travel_sha=args.expect_travel_review_sha256, **binding)
                else:
                    operation = "review_projected_navigation" if args.review_travel else "preview_reviewed_navigation"
                    output = publication[operation](output, args.native_bin, args.native_sha256, **binding)
            elif preflight:
                output = publication["preflight_navigation"](
                    output, args.native_bin, args.native_sha256, profile=profile, source_evidence=source_evidence)
            elif args.verify_existing is not None:
                output = publication["verify_navigation_seed"](
                    output, args.native_bin, args.native_sha256, args.verify_existing,
                    profile=profile, plan_sha=expected, source_evidence=source_evidence)
            else:
                output = publication["publish_projection"](output, args.native_bin, args.native_sha256,
                                                           args.publish, profile=profile,
                                                           navigation_plan_sha256=expected, navigation_source_evidence=source_evidence)
    except (OSError, ValueError, KeyError, TypeError, RecursionError, OverflowError, subprocess.SubprocessError):
        print("navigation handoff refused: source or trusted publication did not verify", file=sys.stderr)
        return 2
    sys.stdout.buffer.write(output)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
