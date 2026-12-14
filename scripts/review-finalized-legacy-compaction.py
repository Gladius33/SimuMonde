#!/usr/bin/env python3
"""Verify a finalized legacy compaction against its retained journal lineage."""
import argparse
import hashlib
import hmac
import json
from pathlib import Path
import runpy
import subprocess

HERE = Path(__file__).resolve().parent
READER = runpy.run_path(str(HERE / "legacy-source-reader.py"))


def review(prior, prior_journal, prior_pins, successor, successor_journal, successor_sha256):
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
    final = {}
    materialized, remaining = READER["historical_source"](
        successor, successor_journal, evidence=final,
    )
    if (remaining != 0
            or not hmac.compare_digest(final["sha256"]["base"], successor_sha256)
            or not hmac.compare_digest(hashlib.sha256(materialized).hexdigest(), successor_sha256)
            or not hmac.compare_digest(final["sha256"]["journal"], hashlib.sha256(b"").hexdigest())
            or replayed != materialized
            or hmac.compare_digest(lineage["sha256"]["base"], successor_sha256)):
        raise ValueError("finalized checkpoint does not match the retained journal tip")
    return {"schema": "simumonde-finalized-compaction-review-v1",
            "source": lineage, "successor_sha256": successor_sha256,
            "remaining_records": 0, "predecessor_records": records,
            "same_materialized_bytes": True, "world_state_migrated": False,
            "published": False}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("predecessor", type=Path)
    parser.add_argument("--predecessor-journal", required=True, type=Path)
    parser.add_argument("--predecessor-pins", required=True, type=Path)
    parser.add_argument("successor", type=Path)
    parser.add_argument("--successor-journal", required=True, type=Path)
    parser.add_argument("--successor-sha256", required=True)
    args = parser.parse_args()
    try:
        witness = review(args.predecessor, args.predecessor_journal, args.predecessor_pins,
                         args.successor, args.successor_journal, args.successor_sha256)
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        parser.exit(2, f"finalized compaction not verified: {error}\n")
    print(json.dumps(witness, sort_keys=True))


if __name__ == "__main__":
    main()
