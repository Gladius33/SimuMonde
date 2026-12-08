#!/usr/bin/env python3
"""Read the clock frontier of a pinned legacy journal after finalized rotation."""

import hashlib
from pathlib import Path
import re
import runpy
import struct

HERE = Path(__file__).resolve().parent
ROTATION = runpy.run_path(str(HERE / "legacy-clock-rotation.py"))
SOURCE = ROTATION["SOURCE"]
ORIGIN = ROTATION["ORIGIN"]
PINS = ROTATION["PINS"]
require = ORIGIN["require"]
SCOPE = "legacy-finalized-rotation-with-independently-pinned-resumed-branch-v1"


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
        raw, count = SOURCE["capture_legacy_pair"](base, journal, None, None, verify_lock, evidence=observed)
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
    return {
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
