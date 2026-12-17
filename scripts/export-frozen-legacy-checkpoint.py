#!/usr/bin/env python3
"""Materialize one externally pinned v3 journal cut into a separate file."""
import argparse
import hashlib
import hmac
import json
from pathlib import Path
import re
import runpy
import subprocess
import sys

HERE = Path(__file__).resolve().parent
READER = runpy.run_path(str(HERE / "legacy-source-reader.py"))
PUBLISH = runpy.run_path(str(HERE / "pinned-native-publication.py"))


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def wire(record):
    return (json.dumps(record, sort_keys=True, separators=(",", ":"), ensure_ascii=True,
                       allow_nan=False) + "\n").encode("ascii")


def require(ok):
    if not ok:
        raise ValueError("the reviewed frozen v3 export does not verify")


def export(args):
    source = args.base
    require(not re.search(r"(?:\.journal|\.compact|\.lock|\.new-[0-9]+)$", source.name))
    require(args.predecessor is None or args.compaction_intent is not None)
    if args.compaction_intent is not None:
        # A reviewed compaction lineage is evidence, not permission to repair,
        # publish or hand its flattened state to the current native receiver.
        require(args.destination is None and args.expect_plan_sha256 is None)
    require((args.destination is None) == (args.expect_plan_sha256 is None))
    if args.destination is not None:
        # Keep the exported historical copy outside the original save family.
        require(args.destination.parent.resolve(strict=True) != source.parent.resolve(strict=True)
                and args.destination.suffix == ".json")
    marker = source.with_name(source.name + ".lock")
    with READER["frozen_legacy_marker"](marker, require_lease=True) as verify_lock:
        evidence = {}
        raw, records = READER["capture_legacy_pair"](
            source, args.journal, args.compaction_intent, args.predecessor, verify_lock, evidence=evidence)
        READER["require_observed_pins"](args.capture_pins, evidence)
        doc = READER["parse_save"](raw)
        require(type(doc.get("v")) is int and doc["v"] == 3 and type(records) is int)
        receipt_count = READER["known_world_shape"](doc, 3)
        require(receipt_count == 0 and sha(raw) == evidence["sha256"]["materialized"])
        plan = {"schema": "simumonde-frozen-legacy-checkpoint-export-v1",
                "source": evidence, "bytes": len(raw), "snapshot_sha256": sha(raw),
                "historical_only": True, "world_state_migrated": False, "published": False}
        if args.destination is not None:
            require(READER["digest"](args.expect_plan_sha256)
                    and hmac.compare_digest(sha(wire(plan)), args.expect_plan_sha256))
            verify_lock()
            PUBLISH["publish_exact_neutral_file"](
                args.destination, raw, staging_prefix=".simumonde-frozen-checkpoint-")
            plan["published"] = True
        return plan


def compare_existing(args):
    # Reconciliation needs only independently retained materialized-byte
    # authority, not the old writer or its lock, and never restarts a replay.
    require(READER["digest"](args.expect_snapshot_sha256))
    raw, identity = READER["regular_input"](args.existing, "already exported checkpoint")
    require(READER["file_identity"](args.existing.lstat()) == identity
            and hmac.compare_digest(sha(raw), args.expect_snapshot_sha256))
    document = READER["parse_save"](raw)
    require(type(document.get("v")) is int and document["v"] == 3
            and READER["known_world_shape"](document, 3) == 0)
    return {"schema": "simumonde-frozen-legacy-checkpoint-receipt-v1",
            "bytes": len(raw), "snapshot_sha256": args.expect_snapshot_sha256,
            "existing_bytes_verified": True, "journal_replayed": False,
            "published": False, "world_state_migrated": False}


def main():
    if sys.argv[1:2] == ["--verify-existing"]:
        parser = argparse.ArgumentParser(description="Verify an exact existing historical checkpoint without replay.")
        parser.add_argument("--verify-existing", dest="existing", required=True, type=Path)
        parser.add_argument("--expect-snapshot-sha256", required=True)
        try:
            result = compare_existing(parser.parse_args())
        except (OSError, ValueError, KeyError, TypeError, RecursionError):
            parser.exit(2, "frozen legacy checkpoint did not verify\n")
        sys.stdout.buffer.write(wire(result))
        return
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("base", type=Path)
    parser.add_argument("--journal", type=Path, required=True)
    parser.add_argument("--capture-pins", type=Path, required=True)
    parser.add_argument("--compaction-intent", type=Path,
                        help="read-only review of the exact pending sibling intent")
    parser.add_argument("--predecessor", type=Path,
                        help="retained predecessor for an already-published successor (review only)")
    parser.add_argument("--destination", type=Path)
    parser.add_argument("--expect-plan-sha256")
    try:
        require(sys.platform.startswith("linux"))
        result = export(parser.parse_args())
    except PUBLISH["PublicationUncertain"]:
        parser.exit(3, "frozen checkpoint may already exist; compare its exact bytes before attempting another export\n")
    except (OSError, ValueError, KeyError, TypeError, RecursionError, subprocess.SubprocessError):
        parser.exit(2, "frozen legacy checkpoint export refused\n")
    sys.stdout.buffer.write(wire(result))


if __name__ == "__main__":
    main()
