#!/usr/bin/env python3
"""Read the clock frontier of a pinned legacy journal after finalized rotation."""

import hashlib
import argparse
from pathlib import Path
import re
import runpy
import struct
import subprocess
import sys

HERE = Path(__file__).resolve().parent
ROTATION = runpy.run_path(str(HERE / "legacy-clock-rotation.py"))
SOURCE = ROTATION["SOURCE"]
ORIGIN = ROTATION["ORIGIN"]
PINS = ROTATION["PINS"]
require = ORIGIN["require"]
SCOPE = "legacy-finalized-rotation-with-independently-pinned-resumed-branch-v1"
TRANSFER_SCHEMA = "simumonde-resumed-legacy-clock-transfer-v1"
TRANSFER_LIMIT = 16384


def check_resumed(base, handoff, handoff_sha, before_pins, after_pins):
    companions = r"\.(?:journal|compact|lock|new-[0-9]+)$"
    require(not re.search(companions, base.name, re.IGNORECASE), "expected a published base path")
    regular = SOURCE["regular_input"]
    image, image_id = regular(handoff, "retained rotation handoff", limit=ORIGIN["PACKAGE_LIMIT"])
    prior, prior_id = regular(before_pins, "trusted rotation pins", limit=PINS["MAX_PIN_BYTES"])
    later, later_id = regular(after_pins, "trusted resumed-cut pins", limit=PINS["MAX_PIN_BYTES"])
    predecessor, _ = ROTATION["verify"]("successor-with-predecessor", image, handoff_sha, prior)
    expected = predecessor["capture"]["sha256"]
    require(expected["base"] == expected["materialized"], "expected the pinned published successor")
    journal = base.with_name(base.name + ".journal")
    lock = base.with_name(base.name + ".lock")
    observed = {}
    with SOURCE["frozen_legacy_marker"](lock, require_lease=True) as verify_lock:
        raw, count = SOURCE["capture_legacy_pair"](
            base, journal, None, None, verify_lock, evidence=observed, forward_clock=True)
        digests = observed["sha256"]
        require(count > 0 and PINS["match_pins"](later, observed), "expected a pinned nonempty resumed journal")
        require(digests["base"] == expected["materialized"] and digests["journal"] != expected["journal"],
                "the resumed journal does not extend the retained successor")
        ident = SOURCE["file_identity"]
        require(all(ident(p.lstat()) == value for p, value in
                    ((handoff, image_id), (before_pins, prior_id), (after_pins, later_id))),
                "trusted evidence changed during capture")
        verify_lock()
    before = predecessor["origin"]
    after = ORIGIN["origin_from_bytes"](raw, SOURCE)
    def clock_time(record):
        return struct.unpack(">d", bytes.fromhex(record["world_time_seconds_f64_be"]))[0]
    require(after["world_tick"] > before["world_tick"] and clock_time(after) > clock_time(before),
            "this clock transition requires forward tick and time movement")
    report = {
        "scope": SCOPE,
        "successor_sha256": digests["base"],
        "resumed_journal_sha256": digests["journal"],
        "resumed_materialized_sha256": hashlib.sha256(raw).hexdigest(),
        "resumed_records": count,
        "previous_world_tick": before["world_tick"],
        "previous_world_time_seconds_f64_be": before["world_time_seconds_f64_be"],
        "world_tick": after["world_tick"],
        "world_time_seconds_f64_be": after["world_time_seconds_f64_be"],
        "legacy_store_repaired": False,
        "world_state_migrated": False,
        "native_clock_started_or_advanced": False,
    }
    evidence = {"preclear_handoff_sha256": hashlib.sha256(image).hexdigest(),
                "preclear_pins_sha256": hashlib.sha256(prior).hexdigest(),
                "resumed_pins_sha256": hashlib.sha256(later).hexdigest()}
    return report, after, evidence


def encode_transfer(report, origin, evidence):
    package = ORIGIN["canonical"]({"schema": TRANSFER_SCHEMA, "evidence": evidence,
                                  "frontier": report, "clock_origin_hex": ORIGIN["encode"](origin).hex()})
    require(len(package) <= TRANSFER_LIMIT, "resumed clock transfer exceeds its bound")
    return package


def is_origin_path(path):
    return not re.search(r"\.(?:journal|compact|lock|new-[0-9]+)$", path.name, re.IGNORECASE)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("base", type=Path)
    parser.add_argument("--preclear-handoff", required=True, type=Path)
    parser.add_argument("--preclear-handoff-sha256", required=True)
    parser.add_argument("--before-pins", required=True, type=Path)
    parser.add_argument("--after-pins", required=True, type=Path)
    origins = parser.add_mutually_exclusive_group()
    origins.add_argument("--export-clock-origin", type=Path,
                         help="write the verified origin and fresh clock to an unused path")
    origins.add_argument("--verify-clock-origin", type=Path,
                         help="compare a received origin to the pinned resumed history without writing")
    origins.add_argument("--export-clock-transfer", type=Path,
                         help="publish a chain-bound neutral transfer to a new file")
    origins.add_argument("--verify-clock-transfer", type=Path,
                         help="compare a chain-bound transfer against independently pinned evidence")
    parser.add_argument("--materialize-verified-clock", type=Path,
                        help="after verifying a transfer, create a fresh native clock at an unused path")
    args = parser.parse_args()
    try:
        require(args.materialize_verified_clock is None or
                (args.verify_clock_transfer is not None and is_origin_path(args.materialize_verified_clock)),
                "native clock publication requires an exact transfer and ordinary output path")
        record, origin, evidence = check_resumed(args.base, args.preclear_handoff, args.preclear_handoff_sha256,
                                       args.before_pins, args.after_pins)
        if args.export_clock_origin is not None:
            require(is_origin_path(args.export_clock_origin), "expected an ordinary origin output path")
            package = ORIGIN["encode"](origin)
            ORIGIN["publish_new"](args.export_clock_origin, package)
            record["exported_origin_sha256"] = hashlib.sha256(package).hexdigest()
        if args.verify_clock_origin is not None:
            require(is_origin_path(args.verify_clock_origin), "expected an ordinary origin input path")
            received, identity = SOURCE["regular_input"](
                args.verify_clock_origin, "received neutral origin", limit=ORIGIN["PACKAGE_LIMIT"])
            require(received == ORIGIN["encode"](origin), "received origin does not match the reviewed history")
            require(SOURCE["file_identity"](args.verify_clock_origin.lstat()) == identity,
                    "received origin changed during verification")
            record["verified_origin_sha256"] = hashlib.sha256(received).hexdigest()
        if args.export_clock_transfer is not None:
            require(is_origin_path(args.export_clock_transfer), "expected an ordinary transfer output path")
            transfer = encode_transfer(record, origin, evidence)
            ORIGIN["publish_new"](args.export_clock_transfer, transfer)
            record["exported_transfer_sha256"] = hashlib.sha256(transfer).hexdigest()
        if args.verify_clock_transfer is not None:
            require(is_origin_path(args.verify_clock_transfer), "expected an ordinary transfer input path")
            received, identity = SOURCE["regular_input"](
                args.verify_clock_transfer, "received neutral transfer", limit=TRANSFER_LIMIT)
            require(received == encode_transfer(record, origin, evidence),
                    "received transfer does not match the reviewed chain")
            require(SOURCE["file_identity"](args.verify_clock_transfer.lstat()) == identity,
                    "received transfer changed during verification")
            record["verified_transfer_sha256"] = hashlib.sha256(received).hexdigest()
            if args.materialize_verified_clock is not None:
                clock = ORIGIN["fresh_clock"]()
                ORIGIN["publish_new"](args.materialize_verified_clock, clock)
                record["native_fresh_checkpoint_sha256"] = hashlib.sha256(clock).hexdigest()
        result = ORIGIN["canonical"](record)
    except (OSError, ValueError, KeyError, TypeError, RecursionError, struct.error,
            subprocess.TimeoutExpired):
        parser.exit(2, "cannot verify the resumed legacy clock frontier\n")
    sys.stdout.buffer.write(result)


if __name__ == "__main__":
    main()
