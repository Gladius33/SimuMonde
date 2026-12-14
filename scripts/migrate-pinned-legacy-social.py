#!/usr/bin/env python3
"""Review and publish a bounded off-duty household cut from a pinned bare v3 save."""

import argparse
import hashlib
import hmac
import json
from pathlib import Path
import runpy
import struct
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
READER = runpy.run_path(str(HERE / "legacy-source-reader.py"))
NATIVE = runpy.run_path(str(HERE / "pinned-native-publication.py"))
LIMIT = (1 << 53) - 1
PROFILE = "simumonde-stationary-social-review-v1"
SCHEMA = "SM-SOCIAL-SEED-V03"
DIRECT_PROFILE = "simumonde-direct-social-review-v1"
DIRECT_SCHEMA = "SM-SOCIAL-SEED-V03-DIRECT"
ROUTED_PROFILE = "simumonde-routed-partner-social-review-v1"
ROUTED_SCHEMA = "SM-SOCIAL-SEED-V03-ROUTED-PARTNER"
ROUTED_HOME_PROFILE = "simumonde-routed-home-rest-energy-review-v1"
ROUTED_HOME_SCHEMA = "SM-SOCIAL-SEED-V03-ROUTED-HOME-ENERGY"
CLOSED_HOME_PROFILE = "simumonde-closed-road-home-rest-energy-review-v1"
CLOSED_HOME_SCHEMA = "SM-SOCIAL-SEED-V03-CLOSED-ROAD-HOME-ENERGY"
BASE_HOME_PROFILE = "simumonde-base-home-admission-review-v1"
BASE_HOME_SCHEMA = "SM-SOCIAL-SEED-V03-BASE-HOME-ADMISSION"
BASE_CLOSED_HOME_PROFILE = "simumonde-base-closed-home-admission-review-v1"
BASE_CLOSED_HOME_SCHEMA = "SM-SOCIAL-SEED-V03-BASE-CLOSED-HOME-ADMISSION"
BASE_ROUTED_HOME_SCHEMA = "SM-SOCIAL-SEED-V03-BASE-ROUTED-HOME-ADMISSION"
HOME_PROFILE = "simumonde-direct-home-return-review-v1"
HOME_SCHEMA = "SM-SOCIAL-SEED-V03-HOME"
REST_PROFILE = "simumonde-home-return-rest-energy-review-v1"
REST_SCHEMA = "SM-SOCIAL-SEED-V03-HOME-ENERGY"
MIXED_PROFILE = "simumonde-mixed-household-journeys-review-v1"
MIXED_SCHEMA = "SM-SOCIAL-SEED-V03-MIXED-ENERGY"
STATUS = b"tick\ttime\tbond\tseed\tid\tx\ty\tgoal_x\tgoal_y\tactivity\tsocial\tsocial_bits\tdeadline\n"


def require(condition):
    if not condition:
        raise ValueError("outside the selected social cut")


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def wire(record):
    return (json.dumps(record, sort_keys=True, separators=(",", ":"), ensure_ascii=True) + "\n").encode()


def integer(v, low, high):
    require(type(v) is int and low <= v <= high)
    return v


def number(v, low, high, *, single=False):
    require(type(v) in (int, float) and low <= v <= high)
    if single:
        require(struct.unpack("<f", struct.pack("<f", v))[0] == v)
    return float(v)


def historic_v3_bonds(save, count):
    """Match the pinned v3 deserializer for the relation column only."""
    slots = (count + 1) // 2
    if "householdTrust" not in save:
        return [60] * slots
    values = save["householdTrust"]
    require(type(values) is list and len(values) == slots)
    result = []
    for value in values:
        # JSON numbers like 60.0 are integers to the archived JavaScript
        # reader, while null, booleans and fractional values are not.
        require(type(value) in (int, float) and 0 <= value <= 100 and value == int(value))
        result.append(int(value))
    return result


def project(raw, *, allow_direct=False, allow_home=False, allow_rest_energy=False, allow_mixed=False, allow_routed=False,
            allow_routed_home=False, allow_closed_home=False, allow_base_home=False, allow_closed_base=False,
            preserve_rate=False, preserve_pause=False):
    require(not (allow_direct and (allow_home or allow_rest_energy))
            and not (allow_mixed and (allow_direct or allow_home or allow_rest_energy))
            and not (allow_routed and (allow_direct or allow_home or allow_rest_energy or allow_mixed))
            and not (allow_routed_home and (allow_direct or allow_home or allow_rest_energy or allow_mixed or allow_routed)))
    require(not (allow_closed_home and (allow_direct or allow_home or allow_rest_energy
                                       or allow_mixed or allow_routed or allow_routed_home)))
    require(not ((allow_base_home or allow_closed_base) and (allow_direct or allow_home or allow_rest_energy
                                    or allow_mixed or allow_routed or allow_routed_home
                                    or allow_closed_home)))
    require(not (allow_base_home and allow_closed_base))
    allow_base_home = allow_base_home or allow_closed_base
    allow_routed_home = allow_routed_home or allow_closed_home
    allow_direct = allow_direct or allow_mixed or allow_routed
    allow_rest_energy = allow_rest_energy or allow_mixed or allow_routed_home or allow_base_home
    allow_home = allow_home or allow_rest_energy
    travelling = allow_direct or allow_home
    save = READER["parse_save"](raw)
    integer(save["v"], 3, 3)
    count = integer(save["capacity"], 2, 32)
    READER["known_world_shape"](save, 3)
    READER["require_native_seed_receipt_handoff"](save)
    require(not READER["neutral_projection_blockers"](save))
    require(type(save.get("paused")) is bool and preserve_pause == save["paused"])
    historical_rate = number(save["speed"], 0.25, 8)
    require(preserve_rate == (historical_rate != 8))
    require(save.get("weather") in ("clair", "nuageux", "pluie"))
    require(all(save.get(field, []) == [] for field in (
        "serviceWaiting", "extraMarketAccounts"
    )))
    require(all(save.get(field, False) is False for field in ("centralSuspended", "eastSuspended")))
    closed = READER["navigation_closure_pairs"](save.get("closedRoads", []))
    require(bool(closed) == (allow_closed_home or allow_closed_base))
    now = number(save["time"], 28800, LIMIT)
    limits, waiting = save.get("capacityOverrides", []), save.get("admissionWaiting", [])
    queue = {}
    if allow_base_home:
        require(type(limits) is list and len(limits) == 1
                and type(limits[0]) is list and len(limits[0]) == 2 and limits[0][0] == "homes")
        limit = integer(limits[0][1], 1, 31)
        require(type(waiting) is list and len(waiting) <= 1)
        if waiting:
            require(type(waiting[0]) is list and len(waiting[0]) == 2 and waiting[0][0] == "homes"
                    and type(waiting[0][1]) is list and 1 <= len(waiting[0][1]) <= count)
        for wait in waiting[0][1] if waiting else ():
            require(type(wait) is list and len(wait) in (2, 3))
            slot = integer(wait[0], 0, count - 1)
            first = number(wait[1], 0, now)
            last = number(wait[-1], first, now)
            require(slot not in queue)
            queue[slot] = (first, last)
    else:
        require(limits == [] and waiting == [])
    tick = integer(save["tickCount"], 0, LIMIT)
    seed = integer(save["seed"], 1, (1 << 32) - 1)
    observer = [number(save[key], 0, limit) for key, limit in (("playerX", 2400), ("playerY", 1600))]
    a = save["arrays"]
    base_routed = allow_base_home and any(a["routeCount"])
    require(not allow_closed_base or (queue and base_routed))
    has_waypoints = allow_routed or allow_routed_home or base_routed
    schema = (BASE_CLOSED_HOME_SCHEMA if allow_closed_base else BASE_ROUTED_HOME_SCHEMA if base_routed else BASE_HOME_SCHEMA if allow_base_home else CLOSED_HOME_SCHEMA if allow_closed_home else ROUTED_HOME_SCHEMA if allow_routed_home
              else ROUTED_SCHEMA if allow_routed
              else MIXED_SCHEMA if allow_mixed else REST_SCHEMA if allow_rest_energy
              else HOME_SCHEMA if allow_home else DIRECT_SCHEMA if allow_direct else SCHEMA)
    rows = [("SM-SOCIAL-PLAYBACK-V1", historical_rate)] if preserve_rate else []
    if preserve_pause:
        rows.append(("SM-SOCIAL-PAUSED-V1",))
    rows.extend(((schema,), (seed, tick, now, *observer, save["weather"], count)))
    if allow_closed_home or allow_closed_base:
        rows.append(("closed-roads", len(closed)))
        rows.extend(("closed", a, b) for a, b in closed)
    if allow_base_home:
        rows.append(("homes-admission", limit, len(queue)))
        rows.extend(("wait", slot, first, last) for slot, (first, last) in queue.items())
    rows.extend(("bond", i, bond) for i, bond in enumerate(historic_v3_bonds(save, count)))
    require(all(value == 0 for key in ("jobs", "employer", "workSeconds") for value in a[key]))
    if not has_waypoints:
        require(all(value == 0 for key in ("routeCount", "routeCursor", "routeNodes") for value in a[key]))
    moving_activities = set()
    for i in range(count):
        check = lambda key, lo, hi: integer(a[key][i], lo, hi)
        check("agentIds", i + 1, i + 1)
        check("health", 75, 100)
        check("energy", 25, 100)
        check("hunger", 0, 74)
        x, y, hx, hy = [number(a[key][i], 0, limit, single=True) for key, limit in (
            ("x", 2400), ("y", 1600), ("homeX", 2400), ("homeY", 1600)
        )]
        gx, gy = [number(a[key][i], 0, cap, single=True)
                  for key, cap in (("goalX", 2400), ("goalY", 1600))]
        moving = check("state", 0, 1)
        activity = check("activity", 0, 6)
        require(activity in ((0, 3, 6) if allow_home else (0, 6)))
        if activity == 3:
            require((gx, gy) == (hx, hy))
        if moving:
            partner = i ^ 1
            require((gx, gy) != (x, y))
            require((allow_home and activity == 3)
                    or (allow_direct and activity == 6 and partner < count
                        and (a["homeX"][partner], a["homeY"][partner]) == (gx, gy)))
            moving_activities.add(activity)
        elif i in queue:
            require(activity == 3 and (gx, gy) == (hx, hy) and (gx, gy) != (x, y))
        else:
            require((gx, gy) == (x, y))
        last = number(a["lastUpdate"][i], 0, now)
        deadline = number(a["nextDecision"][i], 0, LIMIT)
        rem = number(a["socialAcc"][i], -1, 1, single=True)
        require(abs(rem) < 1)
        row = ("resident", i + 1, x, y, hx, hy, last, deadline, check("social", 0, 100),
               rem, activity)
        if travelling:
            row = (*row, gx, gy, moving)
        if allow_rest_energy:
            energy_remainder = number(a["energyAcc"][i], -1, 1, single=True)
            require(abs(energy_remainder) < 1)
            row = (*row, check("energy", 25, 100), energy_remainder)
        if has_waypoints:
            path_length = check("routeCount", 0, 12)
            cursor = check("routeCursor", 0, path_length)
            nodes = [integer(value, 0, 255) for value in a["routeNodes"][12 * i:12 * (i + 1)]]
            require(len(nodes) == 12
                    and (moving == bool(path_length) or (base_routed and moving and path_length == 0))
                    and all(node == 0 for node in nodes[path_length:]))
            row = (*row, path_length, cursor, ",".join(map(str, nodes[:path_length])) or "-")
        rows.append(row)
    require(not travelling or moving_activities or queue or allow_base_home)
    require(not allow_mixed or moving_activities == {3, 6})
    return "".join("\t".join(map(str, row)) + "\n" for row in rows).encode("ascii"), count


PROJECTION_REFUSALS = (ValueError, KeyError, TypeError, RecursionError, struct.error)


def select_household_projection(source):
    """Select a supported shape from exact source bytes, without running Rust."""
    try:
        saved = READER["parse_save"](source)
        rate = number(saved["speed"], 0.25, 8)
        require(type(saved.get("paused")) is bool)
    except PROJECTION_REFUSALS:
        return None
    preserve_rate = rate != 8
    preserve_pause = saved["paused"]
    for profile, options in ((PROFILE, {}), (DIRECT_PROFILE, {"allow_direct": True}),
                             (REST_PROFILE, {"allow_rest_energy": True}), (HOME_PROFILE, {"allow_home": True}),
                             (MIXED_PROFILE, {"allow_mixed": True}), (ROUTED_PROFILE, {"allow_routed": True}),
                             (ROUTED_HOME_PROFILE, {"allow_routed_home": True}),
                             (CLOSED_HOME_PROFILE, {"allow_closed_home": True}),
                             (BASE_HOME_PROFILE, {"allow_base_home": True}),
                             (BASE_CLOSED_HOME_PROFILE, {"allow_closed_base": True})):
        try:
            projection, residents = project(source, preserve_rate=preserve_rate,
                                            preserve_pause=preserve_pause, **options)
        except PROJECTION_REFUSALS:
            continue
        return (profile, sha(projection), residents,
                struct.pack(">d", rate).hex() if preserve_rate else None, preserve_pause)
    return None


def status(result, count):
    require(result.returncode == 0 and not result.stderr and 0 < len(result.stdout) <= 8192
            and result.stdout.startswith(STATUS) and len(result.stdout.splitlines()) == count + 1)
    return result.stdout


def verify_saved_rate(run, candidate, bits, *, base=False):
    require(type(bits) is str and len(bits) == 16 and all(c in "0123456789abcdef" for c in bits))
    rate = struct.unpack(">d", bytes.fromhex(bits))[0]
    require(0.25 <= rate < 8)
    seen = run("base-playback" if base else "playback", candidate)
    require(seen.returncode == 0 and not seen.stderr
            and seen.stdout == f"rate_f64_be\t{bits}\n".encode("ascii"))


def verify_saved_pause(run, candidate, paused, *, base=False):
    require(paused is True)
    result = run("base-pause-state" if base else "pause-state", candidate)
    require(result.returncode == 0 and not result.stderr and result.stdout == b"paused\t1\n")


def requested_profile(args):
    if args.allow_base_closed_road_admission:
        return BASE_CLOSED_HOME_PROFILE
    if args.allow_base_home_admission:
        return BASE_HOME_PROFILE
    if args.allow_closed_road_home_rest_energy:
        return CLOSED_HOME_PROFILE
    if args.allow_routed_home_rest_energy:
        return ROUTED_HOME_PROFILE
    if args.allow_routed_social_trip:
        return ROUTED_PROFILE
    if args.allow_mixed_household_journeys:
        return MIXED_PROFILE
    if args.allow_direct_home_rest_energy:
        return REST_PROFILE
    if args.allow_direct_home_return:
        return HOME_PROFILE
    return DIRECT_PROFILE if args.allow_direct_social_trip else PROFILE


def prepare(args):
    source, _ = READER["captured_native_source"](args.source, None, None, None,
                                                  base_pin=args.source_sha256)
    projection, resident_count = project(source, allow_direct=args.allow_direct_social_trip,
                                         allow_home=args.allow_direct_home_return,
                                         allow_rest_energy=args.allow_direct_home_rest_energy,
                                         allow_mixed=args.allow_mixed_household_journeys,
                                         allow_routed=args.allow_routed_social_trip,
                                         allow_routed_home=args.allow_routed_home_rest_energy,
                                         allow_closed_home=args.allow_closed_road_home_rest_energy,
                                         allow_base_home=args.allow_base_home_admission,
                                         allow_closed_base=args.allow_base_closed_road_admission,
                                         preserve_rate=args.preserve_saved_playback_rate,
                                         preserve_pause=args.preserve_saved_pause)
    base = args.allow_base_home_admission or args.allow_base_closed_road_admission
    rate_evidence = {}
    if args.preserve_saved_playback_rate:
        rate_evidence["playback_rate_f64_be"] = struct.pack(">d", READER["parse_save"](source)["speed"]).hex()
    with tempfile.TemporaryDirectory(prefix="simumonde-social-review-") as work, \
            NATIVE["verified_linux_runner"](args.native_bin, args.native_sha256) as run:
        candidate = Path(work) / "social.bin"
        first = status(run("migrate-v03-social", candidate, input_bytes=projection), resident_count)
        body, identity = READER["regular_input"](candidate, "bounded household", limit=65536)
        if rate_evidence:
            verify_saved_rate(run, candidate, rate_evidence["playback_rate_f64_be"], base=base)
        if args.preserve_saved_pause:
            verify_saved_pause(run, candidate, True, base=base)
        read_command = "base-status" if base else "status"
        require(status(run(read_command, candidate), resident_count) == first
                and READER["regular_input"](candidate, "bounded household", limit=65536)
                == (body, identity))
    return wire({
        "schema": requested_profile(args),
        "source_sha256": args.source_sha256, "native_sha256": args.native_sha256,
        "projection_sha256": sha(projection), "checkpoint_sha256": sha(body),
        "status_sha256": sha(first), "bytes": len(body), "residents": resident_count,
        "household_projection_only": True, "full_world_import": False,
        **rate_evidence,
        **({"saved_paused": True} if args.preserve_saved_pause else {}),
    }), body


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("--source-sha256", required=True)
    parser.add_argument("--native-bin", type=Path, required=True)
    parser.add_argument("--native-sha256", required=True)
    trip_options = parser.add_mutually_exclusive_group()
    trip_options.add_argument("--allow-direct-social-trip", action="store_true",
                              help="select the narrow in-progress direct-to-partner-home profile")
    trip_options.add_argument("--allow-routed-social-trip", action="store_true",
                              help="restore a checked open-road trip to the partner's saved home")
    trip_options.add_argument("--allow-routed-home-rest-energy", action="store_true",
                              help="restore an open-road return to the resident’s own home with the bounded rest meter")
    trip_options.add_argument("--allow-closed-road-home-rest-energy", action="store_true",
                              help="restore a checked home detour with a known closed road and bounded rest meter")
    trip_options.add_argument("--allow-base-home-admission", action="store_true",
                              help="restore the reviewed Base home capacity, queue and abstract rest")
    trip_options.add_argument("--allow-base-closed-road-admission", action="store_true",
                              help="restore an exact Base home queue alongside a validated closed-road detour")
    trip_options.add_argument("--allow-direct-home-return", action="store_true",
                              help="select the narrow in-progress direct return to the resident's own home")
    trip_options.add_argument("--allow-direct-home-rest-energy", action="store_true",
                              help="also restore the bounded abstract rest energy and saved decision clock")
    trip_options.add_argument("--allow-mixed-household-journeys", action="store_true",
                              help="restore both supported direct journey types in the same cut")
    parser.add_argument("--preserve-saved-playback-rate", action="store_true",
                        help="preserve an explicit non-default saved rate instead of substituting 8x")
    parser.add_argument("--preserve-saved-pause", action="store_true",
                        help="restore an already paused cut without advancing it")
    parser.add_argument("--publish", type=Path)
    parser.add_argument("--expect-review-sha256")
    args = parser.parse_args()
    try:
        require((args.publish is None) == (args.expect_review_sha256 is None))
        review, body = prepare(args)
        if args.publish is None:
            sys.stdout.buffer.write(review)
            return 0
        require(READER["digest"](args.expect_review_sha256)
                and hmac.compare_digest(sha(review), args.expect_review_sha256))
        NATIVE["publish_exact_neutral_file"](args.publish, body, staging_prefix=".social-stage-")
    except NATIVE["PublicationUncertain"]:
        print("Publication linked but not confirmed. Inspect the existing checkpoint against the review before retrying.",
              file=sys.stderr)
        return 3
    except (OSError, ValueError, KeyError, TypeError, RecursionError, subprocess.SubprocessError, struct.error):
        print("Social cut refused; no confirmed publication.", file=sys.stderr)
        return 2
    sys.stdout.buffer.write(wire({"schema": requested_profile(args),
                                  "review_sha256": sha(review),
                                  "checkpoint_sha256": sha(body), "published": True}))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
