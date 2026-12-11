#!/usr/bin/env python3
"""Extract a canonical RNG state from an explicitly pinned frozen World."""
import argparse
from pathlib import Path
import runpy
import subprocess

HERE = Path(__file__).resolve().parent


def verified_projection(base, *, base_pin=None, journal=None, pins=None,
                        compaction=None, predecessor=None):
    if (base_pin is None) == (pins is None) or (journal is None) != (pins is None):
        raise ValueError("choose a pinned bare checkpoint or pinned v3 journal")
    if ((compaction is not None and pins is None)
            or (predecessor is not None and compaction is None)):
        raise ValueError("compaction requires independently pinned journal and exact intent")
    reader = runpy.run_path(str(HERE / "legacy-source-reader.py"))
    evidence = {}
    raw, _ = reader["captured_native_source"](
        base, journal, compaction, predecessor, base_pin=base_pin, capture_pins=pins, evidence_out=evidence,
    )
    document = reader["parse_save"](raw)
    version = document.get("v")
    if type(version) is not int or version not in (1, 2, 3) or (pins is not None and version != 3):
        raise ValueError("unsupported checkpoint")
    reader["known_world_shape"](document, version)
    state = document.get("seed")
    if type(state) is not int or not 1 <= state <= 0xffffffff:
        raise ValueError("persisted RNG state must be canonical and nonzero")
    return {"schema": "simumonde-legacy-rng-source-v1", "state": state,
            "legacy_version": version, "source": evidence}


def read_state(base, *, base_pin=None, journal=None, pins=None,
               compaction=None, predecessor=None):
    return verified_projection(base, base_pin=base_pin, journal=journal, pins=pins,
                               compaction=compaction, predecessor=predecessor)["state"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("base", type=Path)
    pinned = parser.add_mutually_exclusive_group(required=True)
    pinned.add_argument("--base-sha256")
    pinned.add_argument("--capture-pins", type=Path)
    parser.add_argument("--journal", type=Path)
    parser.add_argument("--legacy-compaction-intent", type=Path)
    parser.add_argument("--legacy-compaction-predecessor", type=Path)
    args = parser.parse_args()
    try:
        state = read_state(args.base, base_pin=args.base_sha256, journal=args.journal,
                           pins=args.capture_pins, compaction=args.legacy_compaction_intent,
                           predecessor=args.legacy_compaction_predecessor)
    except (OSError, ValueError, KeyError, TypeError, RecursionError, subprocess.SubprocessError):
        parser.exit(2, "frozen RNG state refused\n")
    print(state)


if __name__ == "__main__":
    main()
