#!/usr/bin/env python3
"""Verify a finalized legacy compaction against its retained journal lineage."""
import argparse
import hashlib
import hmac
import json
import os
from pathlib import Path
import runpy
import subprocess

HERE = Path(__file__).resolve().parent
READER = runpy.run_path(str(HERE / "legacy-source-reader.py"))


def sha(data):
    return hashlib.sha256(data).hexdigest()


def read_rotated_successor(successor, journal, intent, lineage):
    # This is deliberately not an import mode. The original intent may still
    # exist after rotation; only an independently retained full chain proves it.
    expected_journal = successor.with_name(successor.name + ".journal")
    expected_intent = successor.with_name(successor.name + ".compact")
    if (os.path.abspath(journal) != os.path.abspath(expected_journal)
            or os.path.abspath(intent) != os.path.abspath(expected_intent)):
        raise ValueError("rotation evidence must name exact sibling files")
    lock = successor.with_name(successor.name + ".lock")
    with READER["frozen_legacy_marker"](lock, require_lease=True) as verify_lock:
        paths = (successor, journal, intent)
        captured = [READER["regular_input"](p, label) for p, label in
                    zip(paths, ("legacy JSON", "rotated journal", "rotation intent"))]
        (base, _), (raw, _), (marker_bytes, _) = captured
        marker = READER["observed_compaction_marker"](marker_bytes)
        old = lineage["sha256"]
        if (raw or marker["previous"] == marker["next"]
                or not all(hmac.compare_digest(marker[k], v) for k, v in
                           (("previous", old["base"]), ("next", sha(base)),
                            ("journal", old["journal"])))):
            raise ValueError("rotation intent does not match the retained full chain")
        verify_lock()
        if any(READER["file_identity"](p.lstat()) != identity
               for p, (_, identity) in zip(paths, captured)):
            raise ValueError("rotation evidence changed during capture")
    return base, {"base": sha(base), "journal": sha(raw), "intent": sha(marker_bytes)}


def review(prior, prior_journal, prior_pins, successor, successor_journal, successor_sha256,
           rotation_intent=None):
    if (prior.resolve() == successor.resolve()
            or prior_journal.resolve() == successor_journal.resolve()
            or not READER["digest"](successor_sha256)):
        raise ValueError("two independently frozen checkpoints and a successor pin are required")
    lineage = {}
    replayed, records = READER["captured_native_source"](
        prior, prior_journal, None, None, capture_pins=prior_pins, evidence_out=lineage,
    )
    if records is None or records < 1:
        raise ValueError("a nonempty retained predecessor journal is required")
    if rotation_intent is None:
        final = {}
        materialized, remaining = READER["historical_source"](
            successor, successor_journal, evidence=final,
        )
        final = final["sha256"]
    else:
        materialized, final = read_rotated_successor(
            successor, successor_journal, rotation_intent, lineage,
        )
        remaining = 0
    if (remaining != 0
            or not hmac.compare_digest(final["base"], successor_sha256)
            or not hmac.compare_digest(sha(materialized), successor_sha256)
            or not hmac.compare_digest(final["journal"], sha(b""))
            or replayed != materialized
            or hmac.compare_digest(lineage["sha256"]["base"], successor_sha256)):
        raise ValueError("finalized checkpoint does not match the retained journal tip")
    receipt = {"schema": "simumonde-finalized-compaction-review-v1",
               "source": lineage, "successor_sha256": successor_sha256,
               "remaining_records": 0, "predecessor_records": records,
               "same_materialized_bytes": True, "world_state_migrated": False,
               "published": False}
    if rotation_intent is not None:
        receipt.update(rotation_intent_sha256=final["intent"],
                       original_intent_removed=False)
    return receipt


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("predecessor", type=Path)
    parser.add_argument("--predecessor-journal", required=True, type=Path)
    parser.add_argument("--predecessor-pins", required=True, type=Path)
    parser.add_argument("successor", type=Path)
    parser.add_argument("--successor-journal", required=True, type=Path)
    parser.add_argument("--successor-sha256", required=True)
    parser.add_argument("--rotation-intent", type=Path, help="review-only sibling marker after journal rotation")
    args = parser.parse_args()
    try:
        witness = review(args.predecessor, args.predecessor_journal, args.predecessor_pins,
                         args.successor, args.successor_journal, args.successor_sha256, args.rotation_intent)
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        parser.exit(2, f"finalized compaction not verified: {error}\n")
    print(json.dumps(witness, sort_keys=True))


if __name__ == "__main__":
    main()
