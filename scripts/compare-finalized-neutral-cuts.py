#!/usr/bin/env python3
"""Compare independently pinned neutral checkpoints on both sides of finalized compaction."""

import argparse
import json
from pathlib import Path
import runpy
import struct
import sys

OVERLAY = runpy.run_path(str(Path(__file__).with_name("extend-neutral-cut-rng.py")))
read, exact_pin, sha, wire, require = (
    OVERLAY[k] for k in ("read", "exact_pin", "sha", "wire", "require")
)
KEYS = {"schema", "source", "successor_sha256", "remaining_records",
        "predecessor_records", "same_materialized_bytes", "world_state_migrated", "published"}


def open_cut(path, digest, plan):
    report, pair, rng = OVERLAY["decode"](read(path, OVERLAY["MAX"]), digest, plan)
    pair_review, bodies = OVERLAY["RECEIVER"]["decode"](
        pair, report["cut_sha256"], report["cut_review_sha256"])
    return report, pair_review, bodies | {"rng": rng}


def compare(receipt, prior, final):
    require(set(receipt) == KEYS and receipt["schema"] == "simumonde-finalized-compaction-review-v1"
            and receipt["same_materialized_bytes"] is True
            and receipt["world_state_migrated"] is False and receipt["published"] is False
            and type(receipt["predecessor_records"]) is int and receipt["predecessor_records"] > 0
            and type(receipt["remaining_records"]) is int and receipt["remaining_records"] == 0)
    before, before_pair, before_members = prior
    after, after_pair, after_members = final
    tip = receipt["successor_sha256"]
    left = before["seed_plan"]["projection"]["source"]
    right = after["seed_plan"]["projection"]["source"]
    require(before["source_sha256"] == after["source_sha256"] == tip
            and left == receipt["source"] and left["records"] == receipt["predecessor_records"]
            and left["sha256"]["base"] != tip
            and right["schema"] == "simumonde-legacy-journal-pins-v1"
            and type(right["records"]) is int and right["records"] == 0
            and right["sha256"] == {"base": tip, "journal": sha(b""), "materialized": tip}
            and before["scenario_sha256"] == after["scenario_sha256"]
            and all(before_pair[name]["native_sha256"] == after_pair[name]["native_sha256"]
                    for name in ("navigation", "admission"))
            and before_members == after_members)
    return {"schema": "simumonde-finalized-neutral-members-comparison-v1",
            "source_sha256": tip,
            "equal_members": {name: sha(raw) for name, raw in before_members.items()},
            "checked_checkpoint_bytes_only": True, "replayed": False,
            "world_state_migrated": False, "published": False}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("receipt", type=Path)
    parser.add_argument("predecessor_overlay", type=Path)
    parser.add_argument("successor_overlay", type=Path)
    for pin in ("receipt-sha256", "predecessor-sha256", "predecessor-plan-sha256",
                "successor-sha256", "successor-plan-sha256"):
        parser.add_argument("--" + pin, required=True)
    args = parser.parse_args()
    try:
        raw = read(args.receipt, 16 * 1024)
        exact_pin(raw, args.receipt_sha256)
        receipt = json.loads(raw.decode("ascii"))
        require((json.dumps(receipt, sort_keys=True) + "\n").encode("ascii") == raw)
        prior = open_cut(args.predecessor_overlay, args.predecessor_sha256,
                         args.predecessor_plan_sha256)
        final = open_cut(args.successor_overlay, args.successor_sha256,
                         args.successor_plan_sha256)
        output = compare(receipt, prior, final)
    except (OSError, ValueError, KeyError, TypeError, RecursionError, struct.error):
        parser.exit(2, "finalized neutral members comparison refused\n")
    sys.stdout.buffer.write(wire(output))


if __name__ == "__main__":
    main()
