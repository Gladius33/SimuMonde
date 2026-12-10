#!/usr/bin/env python3
"""Check an explicitly retained, already verified cut after its journal is cleared."""
import argparse
import hashlib
from pathlib import Path
import re
import runpy
import subprocess
import sys

HERE = Path(__file__).resolve().parent
SOURCE = runpy.run_path(str(HERE / "legacy-source-reader.py"))
ROTATION = runpy.run_path(str(HERE / "legacy-clock-rotation.py"))
ORIGIN = ROTATION["ORIGIN"]
MODE = "successor-with-predecessor"
SCOPE = "legacy-journal-cleared-cut-with-independent-preclear-proof-only"
DIGEST = re.compile(r"[a-f0-9]{64}")


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def require(ok, message):
    if not ok:
        raise ValueError(message)


def observe_cleared(base, expected_base, expected_intent):
    """Observe exactly one stopped post-clear cut, never repair or replay it."""
    require(not re.search(r"\.(?:journal|compact|lock|new-[0-9]+)$", base.name, re.IGNORECASE),
            "expected the published base")
    require(DIGEST.fullmatch(expected_base) and DIGEST.fullmatch(expected_intent),
            "expected exact source and intent pins")
    recognize = SOURCE["regular_input"]
    identity = SOURCE["file_identity"]
    journal = base.with_name(base.name + ".journal")
    intent = base.with_name(base.name + ".compact")
    lock = base.with_name(base.name + ".lock")
    with SOURCE["frozen_legacy_marker"](lock, require_lease=True) as verify_lock:
        raw_base, base_ident = recognize(base, "published successor")
        raw_intent, intent_ident = recognize(intent, "recorded pending intent", limit=4096)
        empty, journal_ident = recognize(journal, "cleared journal", limit=0)
        require(not empty and sha(raw_base) == expected_base and sha(raw_intent) == expected_intent,
                "post-clear cut did not exactly match the retained witness")
        marker = SOURCE["observed_compaction_marker"](raw_intent)
        require(marker["next"] == expected_base and marker["previous"] != expected_base
                and marker["journal"] != sha(b""), "intent does not describe the old nonempty journal")
        verify_lock()
        require(all(identity(p.lstat()) == checked for p, checked in
                    ((base, base_ident), (intent, intent_ident), (journal, journal_ident))),
                "stopped cut changed during capture")
    return raw_base

def verify_cut(base, handoff, pin, pins):
    known = SOURCE["regular_input"]
    image, image_id = known(handoff, "retained handoff", limit=ORIGIN["PACKAGE_LIMIT"])
    witness, witness_id = known(pins, "trusted capture pins", limit=ROTATION["PINS"]["MAX_PIN_BYTES"])
    record, clock = ROTATION["verify"](MODE, image, pin, witness)
    original = record["capture"]["sha256"]
    require(original["base"] == original["materialized"], "handoff is not an exact published successor")
    raw = observe_cleared(base, original["materialized"], original["intent"])
    observed = ORIGIN["origin_from_bytes"](raw, SOURCE)
    require(observed == record["origin"], "published origin does not match the retained proof")
    identity = SOURCE["file_identity"]
    require(identity(handoff.lstat()) == image_id and identity(pins.lstat()) == witness_id,
            "trusted evidence changed during capture")
    return {
        "scope": SCOPE,
        "successor_sha256": sha(raw),
        "preclear_handoff_sha256": pin,
        "world_tick": observed["world_tick"],
        "world_time_seconds_f64_be": observed["world_time_seconds_f64_be"],
        "cleared_journal_observed": True,
        "original_chain_replayed": False,
        "legacy_store_repaired": False,
        "world_state_migrated": False,
        "native_clock_started_or_advanced": False,
    }, clock


def fresh_clock_plan(record, clock):
    """Stable pre-publication receipt; not a reservation or signature."""
    return ORIGIN["canonical"]({
        "schema": "simumonde-cleared-fresh-clock-plan-v1",
        "scope": SCOPE,
        "successor_sha256": record["successor_sha256"],
        "preclear_handoff_sha256": record["preclear_handoff_sha256"],
        "native_checkpoint_sha256": sha(clock),
        "native_checkpoint_bytes": len(clock),
    })


def verify_received_clock(path, expected):
    received, ident = SOURCE["regular_input"](path, "received neutral clock", limit=len(expected))
    require(received == expected and SOURCE["file_identity"](path.lstat()) == ident,
            "the receiving copy is not the exact fresh checkpoint")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("base", type=Path)
    parser.add_argument("--preclear-handoff", type=Path, required=True)
    parser.add_argument("--preclear-handoff-sha256", required=True)
    parser.add_argument("--capture-pins", type=Path, required=True)
    outputs = parser.add_mutually_exclusive_group()
    outputs.add_argument("--materialize-fresh-clock", type=Path)
    outputs.add_argument("--verify-fresh-clock", type=Path)
    outputs.add_argument("--plan-fresh-clock", action="store_true")
    parser.add_argument("--expect-plan-sha256")
    args = parser.parse_args()
    if args.expect_plan_sha256 is not None and args.materialize_fresh_clock is None:
        parser.error("--expect-plan-sha256 requires --materialize-fresh-clock")
    try:
        record, clock = verify_cut(args.base, args.preclear_handoff, args.preclear_handoff_sha256,
                                   args.capture_pins)
        if args.plan_fresh_clock:
            sys.stdout.buffer.write(fresh_clock_plan(record, clock))
            return
        if args.verify_fresh_clock is not None:
            verify_received_clock(args.verify_fresh_clock, clock)
            record["receiving_clock_checked"] = True
            record["native_checkpoint_sha256"] = sha(clock)
        target = args.materialize_fresh_clock
        if target is not None:
            if args.expect_plan_sha256 is not None:
                require(DIGEST.fullmatch(args.expect_plan_sha256)
                        and sha(fresh_clock_plan(record, clock)) == args.expect_plan_sha256,
                        "the reviewed fresh-clock plan did not match")
            require(target.resolve() not in {p.resolve() for p in (args.base, args.preclear_handoff, args.capture_pins)},
                    "the output may not alias trusted evidence")
            ROTATION["publish"](target, clock)
        record["new_fresh_clock_published"] = target is not None
        result = ORIGIN["canonical"](record)
    except (OSError, ValueError, KeyError, TypeError, RecursionError, subprocess.TimeoutExpired):
        parser.exit(2, "cannot verify the cleared cut against the independent pre-clear proof\n")
    sys.stdout.buffer.write(result)


if __name__ == "__main__":
    main()
