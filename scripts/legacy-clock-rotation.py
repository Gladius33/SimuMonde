#!/usr/bin/env python3
"""Hand off verified historical clock metadata from a pinned, stable rotation cut."""

import hashlib
import json
from pathlib import Path
import re
import runpy
import struct
import subprocess
import sys

HERE = Path(__file__).resolve().parent
SCHEMA = "simumonde-legacy-clock-rotation-v1"
SCOPE = "exact-historical-rotation-cut-and-fresh-neutral-clock-only"
MAGIC = b"SMLOR003"
PREFIX = "<8sII"
HEADER_SIZE = struct.calcsize(PREFIX)
MODES = {"empty-pair": "verified_frozen_pair",
         "intent-predecessor": "verified_predecessor_materialization",
         "successor-with-predecessor": "verified_published_successor"}
ORIGIN = runpy.run_path(str(HERE / "legacy-clock-origin.py"))
PINS = runpy.run_path(str(HERE / "legacy-journal-pins.py"))
SOURCE = runpy.run_path(str(HERE / "legacy-source-reader.py"))
PARSER = runpy.run_path(str(HERE / "legacy-clock-lineage.py"))["QuietParser"]
require = ORIGIN["require"]
canonical = ORIGIN["canonical"]


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def expected_capture(mode, evidence):
    return (PINS["valid_pin"](evidence)
            and evidence["evidence"] == MODES[mode]
            and (evidence["records"] == 0 if mode == "empty-pair" else evidence["records"] > 0))


def project(mode, base, journal, pins, intent, predecessor):
    present = (intent is not None, predecessor is not None)
    required = {"empty-pair": (False,False), "intent-predecessor": (True,False),
                "successor-with-predecessor": (True,True)}
    require(present == required[mode], "the selected capture class needs its exact explicit companion files")
    observed = {}
    raw, records = SOURCE["historical_source"](base, journal, intent, predecessor, evidence=observed)
    require(expected_capture(mode, observed) and records == observed["records"],
            "the selected historical capture class did not verify")
    SOURCE["require_observed_pins"](pins, observed)
    return {
        "schema": SCHEMA,
        "scope": SCOPE,
        "capture_mode": mode,
        "capture": observed,
        "origin": ORIGIN["origin_from_bytes"](raw, SOURCE),
        "legacy_store_repaired": False,
    }


def encode(record):
    info, state = canonical(record), ORIGIN["fresh_clock"]()
    packet = struct.pack(PREFIX, MAGIC, len(info), len(state)) + info + state
    complete = packet + hashlib.sha256(packet).digest()
    require(len(complete) <= ORIGIN["PACKAGE_LIMIT"], "origin handoff outside bound")
    return complete


def verify(mode, raw, handoff_pin, capture_pins):
    require(ORIGIN["DIGEST"].fullmatch(handoff_pin) and sha(raw) == handoff_pin,
            "handoff pin did not verify")
    require(HEADER_SIZE + 32 <= len(raw) <= ORIGIN["PACKAGE_LIMIT"]
            and hashlib.sha256(raw[:-32]).digest() == raw[-32:], "invalid envelope")
    magic, record_size, clock_size = struct.unpack_from(PREFIX, raw)
    boundary = HEADER_SIZE + record_size
    require(magic == MAGIC and boundary + clock_size + 32 == len(raw), "wrong envelope type or lengths")
    info = raw[HEADER_SIZE:boundary]
    record = json.loads(info.decode("ascii"), object_pairs_hook=PINS["unique_object"],
                        parse_constant=PINS["refuse_constant"])
    schema = {"schema", "scope", "capture_mode", "capture", "origin", "legacy_store_repaired"}
    require(type(record) is dict and set(record) == schema and record["schema"] == SCHEMA
            and record["scope"] == SCOPE and record["capture_mode"] == mode
            and record["legacy_store_repaired"] is False and info == canonical(record), "wrong record scope")
    evidence = record["capture"]
    require(expected_capture(mode, evidence) and PINS["match_pins"](capture_pins, evidence),
            "independently trusted capture pins did not verify")
    bare_image = ORIGIN["encode"](record["origin"])
    _, clock = ORIGIN["verify"](bare_image, sha(bare_image), evidence["sha256"]["materialized"])
    require(clock == raw[boundary:-32], "expected exact fresh native bytes")
    return record, clock


def publish(destination, raw):
    require(not re.search(r"\.(?:journal|compact|lock|new-[0-9]+)$", destination.name, re.IGNORECASE),
            "an output may not masquerade as a legacy companion or coordination file")
    ORIGIN["publish_new"](destination, raw)


def main():
    parser = PARSER(description=__doc__)
    parser.add_argument("source", type=Path, help="frozen World base or rotation handoff")
    parser.add_argument("--mode", choices=MODES, required=True)
    parser.add_argument("--capture-pins", type=Path, required=True)
    parser.add_argument("--legacy-journal", type=Path)
    parser.add_argument("--legacy-compaction-intent", type=Path)
    parser.add_argument("--legacy-compaction-predecessor", type=Path)
    parser.add_argument("--handoff-sha256")
    outputs = parser.add_mutually_exclusive_group()
    outputs.add_argument("--output-handoff", type=Path)
    outputs.add_argument("--materialize-clock", type=Path)
    outputs.add_argument("--verify-clock", type=Path)
    args = parser.parse_args()
    try:
        if args.handoff_sha256 is not None:
            require(all(p is None for p in (args.legacy_journal, args.legacy_compaction_intent,
                                           args.legacy_compaction_predecessor, args.output_handoff)),
                    "handoff verification may not reopen a legacy store")
            raw, _ = SOURCE["regular_input"](args.source, "rotation handoff", limit=ORIGIN["PACKAGE_LIMIT"])
            pin_raw, identity = SOURCE["regular_input"](args.capture_pins, "trusted capture pins",
                                                         limit=PINS["MAX_PIN_BYTES"])
            require(SOURCE["file_identity"](args.capture_pins.lstat()) == identity, "pins changed during verification")
            record, clock = verify(args.mode, raw, args.handoff_sha256, pin_raw)
            if args.verify_clock is not None:
                received, identity = SOURCE["regular_input"](args.verify_clock, "received neutral clock",
                                                               limit=len(clock))
                require(SOURCE["file_identity"](args.verify_clock.lstat()) == identity and received == clock,
                        "the receiving copy is not the exact fresh checkpoint")
            if args.materialize_clock is not None:
                publish(args.materialize_clock, clock)
            result = canonical({"rotation_cut": record, "handoff_sha256": args.handoff_sha256,
                                "native_checkpoint_sha256": sha(clock),
                                "new_clock_published": args.materialize_clock is not None,
                                "receiving_clock_checked": args.verify_clock is not None,
                                "native_clock_started_or_advanced": False})
        else:
            require(args.legacy_journal is not None and args.materialize_clock is None
                    and args.verify_clock is None,
                    "legacy journal must be explicit, and native bytes require a verified package")
            record = project(args.mode, args.source, args.legacy_journal, args.capture_pins,
                             args.legacy_compaction_intent, args.legacy_compaction_predecessor)
            if args.output_handoff is None:
                result = canonical(record)
            else:
                package = encode(record)
                publish(args.output_handoff, package)
                result = canonical({"scope": SCOPE, "handoff_sha256": sha(package),
                                    "new_file_published": True, "legacy_store_repaired": False})
    except (OSError, ValueError, KeyError, TypeError, RecursionError, subprocess.TimeoutExpired):
        parser.exit(2, "cannot verify an exact historical rotation cut\n")
    sys.stdout.buffer.write(result)


if __name__ == "__main__":
    main()
