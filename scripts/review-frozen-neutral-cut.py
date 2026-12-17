#!/usr/bin/env python3
"""Review and publish a neutral cut from a separately approved frozen export."""
import argparse
import hmac
import json
import os
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
CUT = runpy.run_path(str(HERE / "review-neutral-world-cut.py"))
READ = runpy.run_path(str(HERE / "legacy-source-reader.py"))
PINS = runpy.run_path(str(HERE / "legacy-journal-pins.py"))
PLAN_KEYS = {"schema", "source", "bytes", "snapshot_sha256", "historical_only",
             "world_state_migrated", "published"}


def require(ok):
    if not ok:
        raise ValueError("the approved frozen export did not verify")


def approved_export_plan(plan_path, expected, capture_pins=None):
    sha, wire = CUT["sha"], CUT["wire"]
    require(READ["digest"](expected))
    manifest, _ = READ["regular_input"](plan_path, "approved export plan", limit=8192)
    require(hmac.compare_digest(sha(manifest), expected))
    plan = json.loads(manifest, object_pairs_hook=PINS["unique_object"],
                      parse_constant=PINS["refuse_constant"])
    require(type(plan) is dict and plan.keys() == PLAN_KEYS and wire(plan) == manifest
            and plan["schema"] == "simumonde-frozen-legacy-checkpoint-export-v1"
            and plan["historical_only"] is True and plan["world_state_migrated"] is False
            and plan["published"] is False and PINS["valid_pin"](plan["source"])
            and plan["source"]["evidence"] == "verified_frozen_pair"
            and READ["digest"](plan["snapshot_sha256"])
            and plan["source"]["sha256"]["materialized"] == plan["snapshot_sha256"]
            and type(plan["bytes"]) is int and 0 < plan["bytes"] <= READ["MAX_JSON"])
    if capture_pins is not None:
        READ["require_observed_pins"](capture_pins, plan["source"])
    return plan


def approved_snapshot(snapshot_path, plan_path, expected, capture_pins=None):
    sha = CUT["sha"]
    plan = approved_export_plan(plan_path, expected, capture_pins)
    snapshot, _ = READ["regular_input"](snapshot_path, "reviewed frozen export")
    require(len(snapshot) == plan["bytes"]
            and hmac.compare_digest(sha(snapshot), plan["snapshot_sha256"]))
    doc = READ["parse_save"](snapshot)
    require(type(doc.get("v")) is int and doc["v"] == 3 and READ["known_world_shape"](doc, 3) == 0)
    return snapshot, plan["snapshot_sha256"]


def run(args, work):
    sha, wire = CUT["sha"], CUT["wire"]
    source_path = args.snapshot
    capture_pins = args.expect_capture_pins
    snapshot, source_pin = approved_snapshot(
        source_path, args.export_plan, args.expect_export_plan_sha256, capture_pins)
    require((args.publish is None) == (args.expect_review_sha256 is None))
    if args.publish is not None:
        require(not os.path.lexists(args.publish) and READ["digest"](args.expect_review_sha256))
    args.source = work / "verified-input.json"
    args.source.write_bytes(snapshot)
    # The native cut asserts verified bare bytes; it does not pretend the
    # original journal was replayed here. The wrapper binds the approved plan.
    args.source_sha256 = source_pin
    args.capture_pins = args.legacy_journal = args.legacy_compaction_intent = None
    args.legacy_compaction_predecessor = None
    native, artifacts = CUT["prepare"](args, work)
    report = {"schema": "simumonde-reviewed-frozen-neutral-cut-v1",
              "approved_export_plan_sha256": args.expect_export_plan_sha256,
              "native_review_sha256": sha(wire(native)), "native_review": native,
              "source_sha256": source_pin, "journal_replayed": False,
              "world_state_migrated": False, "published": False}
    if args.publish is not None:
        require(hmac.compare_digest(sha(wire(report)), args.expect_review_sha256))
        payload = CUT["materialize"](args, work, native, artifacts)
        message = {"schema": "simumonde-frozen-neutral-cut-publication-v1",
                   "approved_export_plan_sha256": args.expect_export_plan_sha256,
                   "approved_review_sha256": args.expect_review_sha256,
                   "native_review_sha256": report["native_review_sha256"],
                   "bundle_sha256": sha(payload), "world_state_migrated": False,
                   "journal_replayed": False, "published": True}
        try:
            CUT["publish_new"](args.publish, payload)
        except CUT["NATIVE"]["PublicationUncertain"]:
            message["published"] = None
            sys.stdout.buffer.write(wire(message))
            raise
        return message
    return report



def validate_approved_review(report):
    expected = {"schema", "approved_export_plan_sha256", "native_review_sha256", "native_review",
                "source_sha256", "journal_replayed", "world_state_migrated", "published"}
    require(type(report) is dict and report.keys() == expected
            and report["schema"] == "simumonde-reviewed-frozen-neutral-cut-v1"
            and report["published"] is report["world_state_migrated"] is report["journal_replayed"] is False
            and all(READ["digest"](report[key]) for key in
                    ("approved_export_plan_sha256", "native_review_sha256", "source_sha256")))
    return report


def load_approved_review(path, pin):
    sha, wire = CUT["sha"], CUT["wire"]
    require(READ["digest"](pin))
    raw, _ = READ["regular_input"](path, "approved detached review", limit=CUT["MAX_HEADER"])
    require(hmac.compare_digest(sha(raw), pin))
    report = json.loads(raw, object_pairs_hook=PINS["unique_object"], parse_constant=PINS["refuse_constant"])
    require(raw == wire(report))
    return validate_approved_review(report)


def bind_native_review(report, native):
    require(native == report["native_review"]
            and CUT["sha"](CUT["wire"](native)) == report["native_review_sha256"]
            and native["source_sha256"] == report["source_sha256"]
            and native["navigation"]["source"]["evidence"] == "verified_bare")


def verify_existing():
    parser = argparse.ArgumentParser(description="Reconcile a frozen neutral bundle without rerunning engines.")
    parser.add_argument("--verify-existing", dest="bundle", type=Path, required=True)
    parser.add_argument("--bundle-sha256", required=True)
    parser.add_argument("--approved-review", type=Path, required=True)
    parser.add_argument("--expect-review-sha256", required=True)
    parser.add_argument("--export-plan", type=Path,
                        help="also verify the export plan named by the approved review")
    parser.add_argument("--expect-capture-pins", type=Path,
                        help="independent archived capture pins, used with --export-plan")
    args = parser.parse_args()
    if (args.export_plan is None) != (args.expect_capture_pins is None):
        parser.error("--export-plan and --expect-capture-pins must be supplied together")
    sha, wire = CUT["sha"], CUT["wire"]
    try:
        require(all(READ["digest"](pin) for pin in (args.bundle_sha256, args.expect_review_sha256)))
        report = load_approved_review(args.approved_review, args.expect_review_sha256)
        if args.export_plan is not None:
            plan = approved_export_plan(args.export_plan, report["approved_export_plan_sha256"],
                                        args.expect_capture_pins)
            require(hmac.compare_digest(plan["snapshot_sha256"], report["source_sha256"]))
        bundle, _ = READ["regular_input"](args.bundle, "existing detached bundle", limit=CUT["MAX_BUNDLE"])
        decode = runpy.run_path(str(HERE / "receive-neutral-world-cut.py"))["decode"]
        native, _ = decode(bundle, args.bundle_sha256, report["native_review_sha256"])
        bind_native_review(report, native)
    except (OSError, ValueError, KeyError, TypeError, RecursionError, OverflowError):
        parser.exit(2, "existing frozen neutral bundle did not verify\n")
    receipt = {"schema": "simumonde-frozen-neutral-cut-reconciliation-v1",
                                 "approved_review_sha256": args.expect_review_sha256,
                                 "approved_export_plan_sha256": report["approved_export_plan_sha256"],
                                 "native_review_sha256": report["native_review_sha256"],
                                 "bundle_sha256": args.bundle_sha256,
                                 "existing_bundle_verified": True, "native_executed": False,
                                 "journal_replayed": False, "world_state_migrated": False,
                                 "published": False}
    if args.export_plan is not None:
        receipt["capture_pins_matched"] = True
    sys.stdout.buffer.write(wire(receipt))


def main():
    if sys.argv[1:2] == ["--verify-existing"]:
        return verify_existing()
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("snapshot", type=Path)
    parser.add_argument("--export-plan", type=Path, required=True)
    parser.add_argument("--expect-export-plan-sha256", required=True)
    parser.add_argument("--expect-capture-pins", type=Path,
                        help="also verify independently retained capture pins before native review")
    parser.add_argument("--known-layout", choices=CUT["PROFILES"], default=CUT["LAYOUT"])
    parser.add_argument("--freeze-effective-capacity", action="store_true")
    for component in ("navigation", "admission"):
        parser.add_argument(f"--{component}-bin", type=Path, required=True)
        parser.add_argument(f"--{component}-sha256", required=True)
    parser.add_argument("--ttl-seconds", type=int, required=True)
    parser.add_argument("--publish", type=Path)
    parser.add_argument("--expect-review-sha256")
    try:
        require(sys.platform.startswith("linux"))
        args = parser.parse_args()
        with tempfile.TemporaryDirectory(prefix="simumonde-frozen-neutral-") as directory:
            result = run(args, Path(directory))
    except CUT["NATIVE"]["PublicationUncertain"]:
        parser.exit(3, "publication may exist; verify the exact bundle rather than retrying\n")
    except (OSError, ValueError, KeyError, TypeError, RecursionError, OverflowError, subprocess.SubprocessError):
        parser.exit(2, "frozen neutral cut refused\n")
    sys.stdout.buffer.write(CUT["wire"](result))


if __name__ == "__main__":
    main()
