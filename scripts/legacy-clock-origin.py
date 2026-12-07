#!/usr/bin/env python3
"""Project an exact frozen World origin without importing any legacy world state."""

import argparse
import hashlib
import json
from pathlib import Path
import runpy
import struct
import subprocess
import sys

HERE = Path(__file__).resolve().parent
RESTART_SCHEMA = "simumonde-legacy-clock-origin-v1"
SCOPE = "world-origin-metadata-and-fresh-neutral-clock-only"
CONFIG = {"tick_ms": 100, "max_catch_up": 4, "max_gap_ms": 1000, "max_debt_ms": 2000}


def canonical(value):
    return (json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=True,
                       allow_nan=False) + "\n").encode("ascii")


def require(ok, message):
    if not ok:
        raise ValueError(message)


def project(source, base_pin):
    reader = runpy.run_path(str(HERE / "legacy-source-reader.py"))
    require(reader["digest"](base_pin), "expected an exact frozen bare source pin")
    raw, records = reader["captured_native_source"](source, None, None, None, base_pin=base_pin)
    require(records is None, "clock origin accepts only frozen bare sources")
    world = reader["parse_save"](raw)
    version = world.get("v")
    require(type(version) is int and version == 3, "clock origin accepts only World v3")
    reader["known_world_shape"](world, version)
    reader["require_native_seed_receipt_handoff"](world)
    tick = reader["uint"](world["tickCount"], "tickCount")
    time = world["time"]
    speed = world.get("speed")
    paused = world.get("paused")
    require(0 <= time <= reader["MAX_SAFE"], "outside the supported world time range")
    require(type(speed) in (int, float) and speed == 1 and paused is False,
            "an explicit unpaused 1x source is required")
    return {
        "schema": RESTART_SCHEMA,
        "scope": SCOPE,
        "archive_source_sha256": hashlib.sha256(raw).hexdigest(),
        "world_version": version,
        "world_tick": tick,
        "world_time_seconds_f64_be": struct.pack(">d", float(time)).hex(),
        "world_speed": 1,
        "world_paused": False,
        "native_clock_config": CONFIG,
        "native_counters_start_at_zero": True,
        "world_state_migrated": False,
        "historical_receipts_migrated": False,
        "world_time_reconstructed_from_native_ticks": False,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="frozen bare published World v3 file")
    parser.add_argument("--source-sha256", required=True, help="trusted digest of the complete frozen source")
    args = parser.parse_args()
    try:
        result = canonical(project(args.source, args.source_sha256))
    except (OSError, ValueError, KeyError, TypeError, RecursionError, subprocess.TimeoutExpired):
        parser.exit(2, "cannot project an exact frozen legacy clock origin\n")
    sys.stdout.buffer.write(result)


if __name__ == "__main__":
    main()
