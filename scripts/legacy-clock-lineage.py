#!/usr/bin/env python3
"""Verify a frozen base and retained journal before reading the World clock cut."""

import argparse
import hashlib
import json
from pathlib import Path
import runpy
import struct
import subprocess
import sys

HERE = Path(__file__).resolve().parent
SCHEMA = "simumonde-legacy-clock-lineage-v1"
SCOPE = "verified-frozen-pair-world-origin-and-fresh-neutral-clock-only"
MAGIC = b"SMLOR002"


class QuietParser(argparse.ArgumentParser):
    def error(self, _message):
        self.exit(2, "frozen clock lineage refused: invalid arguments\n")


def project(base, journal, pins):
    reader = runpy.run_path(str(HERE / "legacy-source-reader.py"))
    origin = runpy.run_path(str(HERE / "legacy-clock-origin.py"))
    observed = {}
    raw, records = reader["historical_source"](base, journal, evidence=observed)
    origin["require"](type(records) is int and records > 0, "frozen clock lineage requires a nonempty replay")
    reader["require_observed_pins"](pins, observed)
    return {
        "schema": SCHEMA,
        "scope": SCOPE,
        "frozen_pair": observed,
        "origin": origin["origin_from_bytes"](raw, reader),
    }


def encode(lineage, origin):
    record, clock = origin["canonical"](lineage), origin["fresh_clock"]()
    body = MAGIC + struct.pack("<II", len(record), len(clock)) + record + clock
    result = body + hashlib.sha256(body).digest()
    origin["require"](len(result) <= origin["PACKAGE_LIMIT"], "lineage handoff exceeds the bound")
    return result


def verify(raw, handoff_pin, capture_pins, origin, helper):
    require = origin["require"]
    require(origin["DIGEST"].fullmatch(handoff_pin) and len(raw) >= 48
            and len(raw) <= origin["PACKAGE_LIMIT"]
            and hashlib.sha256(raw).hexdigest() == handoff_pin, "handoff pin did not verify")
    require(raw.startswith(MAGIC) and hashlib.sha256(raw[:-32]).digest() == raw[-32:],
            "invalid lineage handoff envelope")
    record_size, clock_size = struct.unpack_from("<II", raw, 8)
    split = 16 + record_size
    require(split + clock_size + 32 == len(raw), "invalid lineage field lengths")
    record = raw[16:split]
    clock = raw[split:-32]
    lineage = json.loads(record.decode("ascii"), object_pairs_hook=helper["unique_object"],
                         parse_constant=helper["refuse_constant"])
    require(type(lineage) is dict and set(lineage) == {"schema", "scope", "frozen_pair", "origin"}
            and lineage["schema"] == SCHEMA and lineage["scope"] == SCOPE
            and record == origin["canonical"](lineage), "invalid canonical lineage record")
    pair = lineage["frozen_pair"]
    require(helper["match_pins"](capture_pins, pair)
            and pair["evidence"] == "verified_frozen_pair" and pair["records"] > 0,
            "trusted frozen pair did not match")

    # Reuse the bare decoder's exact coordinate, scope and fresh-byte checks.
    # The source of those coordinates is the *materialized* bytes, not the base.
    equivalent = origin["encode"](lineage["origin"])
    _, neutral = origin["verify"](equivalent, hashlib.sha256(equivalent).hexdigest(),
                                  pair["sha256"]["materialized"])
    require(clock == neutral, "handoff does not contain a fresh neutral checkpoint")
    return lineage, clock


def main():
    parser = QuietParser(description=__doc__)
    parser.add_argument("source", type=Path, help="frozen World base or exact lineage handoff")
    parser.add_argument("--capture-pins", type=Path, required=True)
    parser.add_argument("--legacy-journal", type=Path)
    parser.add_argument("--handoff-sha256")
    outputs = parser.add_mutually_exclusive_group()
    outputs.add_argument("--output-handoff", type=Path)
    outputs.add_argument("--materialize-clock", type=Path)
    outputs.add_argument("--verify-clock", type=Path, help="check the receiving copy without opening a native clock")
    args = parser.parse_args()
    try:
        origin = runpy.run_path(str(HERE / "legacy-clock-origin.py"))
        publish, canon, require = (origin[k] for k in ("publish_new", "canonical", "require"))
        if args.handoff_sha256 is not None:
            require(args.legacy_journal is None and args.output_handoff is None,
                    "handoff verification may not reopen or rebuild a legacy capture")
            reader = runpy.run_path(str(HERE / "legacy-source-reader.py"))
            helper = runpy.run_path(str(HERE / "legacy-journal-pins.py"))
            raw, _ = reader["regular_input"](args.source, "lineage handoff", limit=origin["PACKAGE_LIMIT"])
            pins, identity = reader["regular_input"](args.capture_pins, "trusted journal pins",
                                                      limit=helper["MAX_PIN_BYTES"])
            require(reader["file_identity"](args.capture_pins.lstat()) == identity,
                    "capture pins changed during input")
            lineage, clock = verify(raw, args.handoff_sha256, pins, origin, helper)
            if args.verify_clock is not None:
                received, identity = reader["regular_input"](args.verify_clock, "received neutral clock",
                                                              limit=len(clock))
                require(reader["file_identity"](args.verify_clock.lstat()) == identity and received == clock,
                        "the receiving copy is not the exact fresh checkpoint")
            if args.materialize_clock is not None:
                publish(args.materialize_clock, clock)
            result = canon({"lineage": lineage, "handoff_sha256": args.handoff_sha256,
                            "native_checkpoint_sha256": hashlib.sha256(clock).hexdigest(),
                            "new_clock_published": args.materialize_clock is not None,
                            "receiving_clock_checked": args.verify_clock is not None,
                            "native_clock_started_or_advanced": False})
        else:
            require(args.legacy_journal is not None and args.materialize_clock is None
                    and args.verify_clock is None,
                    "a fresh lineage requires the exact frozen journal sibling")
            lineage = project(args.source, args.legacy_journal, args.capture_pins)
            if args.output_handoff is None:
                result = canon(lineage)
            else:
                package = encode(lineage, origin)
                publish(args.output_handoff, package)
                result = canon({"scope": SCOPE, "handoff_sha256": hashlib.sha256(package).hexdigest(),
                                "new_file_published": True, "world_state_migrated": False})
    except (OSError, ValueError, KeyError, TypeError, RecursionError, subprocess.TimeoutExpired):
        parser.exit(2, "cannot verify an exact frozen clock lineage\n")
    sys.stdout.buffer.write(result)


if __name__ == "__main__":
    main()
