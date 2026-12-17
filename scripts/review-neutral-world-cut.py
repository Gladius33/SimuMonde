#!/usr/bin/env python3
"""Review independent Rust continuations of one exact historical v3 cut."""
import argparse
import hashlib
import hmac
import json
import os
from pathlib import Path
import runpy
import struct
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
SCHEMA = "simumonde-neutral-world-cut-review-v1"
LAYOUT = "v0.4.126-base"
NAVIGATION = "legacy-base-navigation-cut"
MAP_LAYOUT = "v0.4.126-base-full"
PLACES = ("market", "clinic", "farm", "homes", "depot")
EAST_LAYOUT = "v0.4.126-east"
PROFILES = {
    LAYOUT: (NAVIGATION, MAP_LAYOUT, PLACES),
    EAST_LAYOUT: ("legacy-east-navigation-cut", "v0.4.126-east-full", (*PLACES, "market-east")),
}
MAGIC = b"SMCUT001"
MAX_PART = 4 * 1024 * 1024
MAX_HEADER = 32768
MAX_BUNDLE = len(MAGIC) + 12 + MAX_HEADER + 2 * MAX_PART
MEMBERS = ("navigation", "admission")
NATIVE = runpy.run_path(str(HERE / "pinned-native-publication.py"))
MAX_NAVIGATION_POPULATION = NATIVE["MAX_NAVIGATION_POPULATION"]


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def wire(record):
    return (json.dumps(record, sort_keys=True, separators=(",", ":"), ensure_ascii=True,
                       allow_nan=False) + "\n").encode("ascii")


def require(ok):
    if not ok:
        raise ValueError("the two neutral continuations did not verify")


def add_source_options(parser):
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--source-sha256")
    source.add_argument("--capture-pins", type=Path)
    parser.add_argument("--legacy-journal", type=Path)
    parser.add_argument("--legacy-compaction-intent", type=Path)
    parser.add_argument("--legacy-compaction-predecessor", type=Path)


def source_options(args):
    opts = {"base_pin": args.source_sha256, "capture_pins": args.capture_pins,
            "journal": args.legacy_journal, "compaction": args.legacy_compaction_intent,
            "predecessor": args.legacy_compaction_predecessor}
    require((opts["base_pin"] is None) != (opts["capture_pins"] is None)
            and (opts["journal"] is None) == (opts["capture_pins"] is None)
            and (opts["compaction"] is None or opts["journal"] is not None)
            and (opts["predecessor"] is None or opts["compaction"] is not None))
    return opts


def require_source_evidence(proof, pin):
    require(type(proof) is dict and type(pin) is str
            and len(pin) == 64 and all(c in "0123456789abcdef" for c in pin))
    if proof.get("schema") == "simumonde-legacy-bare-source-v1":
        require(proof == {"schema": "simumonde-legacy-bare-source-v1", "evidence": "verified_bare",
                          "sha256": {"base": pin, "materialized": pin}})
    else:
        pins = runpy.run_path(str(HERE / "legacy-journal-pins.py"))
        require(pins["valid_pin"](proof) and proof["sha256"]["materialized"] == pin)


def require_cut_source(review):
    proof = review["navigation"]["source"]
    require(proof == review["admission"]["source"])
    require_source_evidence(proof, review["source_sha256"])


def require_cut_layout(review):
    layout = review.get("layout", LAYOUT)
    require(layout in PROFILES and ("layout" not in review or layout == EAST_LAYOUT))
    profile, _, places = PROFILES[layout]
    if "frozen_effective_capacity" in review:
        limits = review["frozen_effective_capacity"]
        allowed = {"market", "market-east"}.intersection(places)
        require(type(limits) is dict and 0 < len(limits) <= len(allowed) and limits.keys() <= allowed
                and all(type(value) is int and value == 0 for value in limits.values()))
    geometry = profile.split("-")[1]
    require(review["navigation"]["geometry"] == geometry
            and review["navigation"]["population"] == review["admission"]["residents"] == review["population"]
            and type(review["admission"]["places"]) is int
            and review["admission"]["places"] == len(places))
    return profile, places


def project_exact_cut(args, work):
    """Create both neutral input projections from one verified materialized buffer."""
    reader = runpy.run_path(str(HERE / "legacy-source-reader.py"))
    layout = getattr(args, "known_layout", LAYOUT)
    _, map_layout, places = PROFILES[layout]
    freeze = getattr(args, "freeze_effective_capacity", False)
    frozen_limits = {} if freeze else None
    evidence = {}
    source, _ = reader["captured_native_source"](
        args.source, **source_options(args), evidence_out=evidence,
    )
    materialized = evidence["sha256"]["materialized"]
    require(hmac.compare_digest(sha(source), materialized))
    snapshot = work / "frozen.json"
    # Both component adapters read exactly the same materialized buffer.
    # Preserve the original journal/intent provenance in both native plans.
    snapshot.write_bytes(source)
    artifacts = {}
    nav = runpy.run_path(str(HERE / "migrate-pinned-legacy-navigation.py"))
    artifacts["navigation"] = nav["project"](snapshot, materialized, None, None, None, None,
                                               layout=layout, freeze_effective_capacity=freeze,
                                               frozen_limits_out=frozen_limits)
    adm = runpy.run_path(str(HERE / "export-legacy-neutral-admission.py"))
    artifacts["admission"] = adm["export_map"](snapshot, materialized, layout=map_layout,
                                               places=places, freeze_effective_capacity=freeze)
    artifacts["registry"] = adm["full_registry_manifest"](map_layout)
    require(hmac.compare_digest(sha(snapshot.read_bytes()), materialized))
    return layout, snapshot, evidence, artifacts, frozen_limits


def source_projection_review(layout, evidence, artifacts, frozen_limits):
    """Describe exact proposed inputs; never substitute for native approval."""
    pin = evidence["sha256"]["materialized"]
    require_source_evidence(evidence, pin)
    report = {
        "schema": "simumonde-neutral-source-projection-review-v1",
        "source_sha256": pin,
        "layout": layout,
        "projected_inputs": {name: {"sha256": sha(artifacts[name]), "size_bytes": len(artifacts[name])}
                             for name in (*MEMBERS, "registry")},
        "native_verified": False,
        "published": False,
        "world_state_migrated": False,
    }
    if evidence["evidence"] != "verified_bare":
        # The same terminal bytes may be available as a bare file or via
        # several different captures. Never let a source-only digest silently
        # authorize a different base, journal, intent or retained predecessor.
        report["schema"] = "simumonde-neutral-source-projection-review-v2"
        report["capture_evidence"] = evidence
    if frozen_limits is not None:
        report["frozen_effective_capacity"] = frozen_limits
    return report


def prepare(args, work):
    reader = runpy.run_path(str(HERE / "legacy-source-reader.py"))
    require(all(reader["digest"](pin) for pin in (args.navigation_sha256, args.admission_sha256)))
    require(0 <= args.ttl_seconds <= 86400)
    layout, snapshot, evidence, artifacts, frozen_limits = project_exact_cut(args, work)
    materialized = evidence["sha256"]["materialized"]
    profile, _, places = PROFILES[layout]
    approved_projection = getattr(args, "expect_source_review_sha256", None)
    if approved_projection is not None:
        require(reader["digest"](approved_projection) and hmac.compare_digest(
            approved_projection, sha(wire(source_projection_review(layout, evidence, artifacts, frozen_limits)))))
    native = NATIVE
    nav_plan = native["preflight_navigation"](
        artifacts["navigation"], args.navigation_bin, args.navigation_sha256,
        profile=profile, source_evidence=evidence,
    )
    adm_plan = native["preflight_clock_admission"](
        artifacts["admission"], args.admission_bin, args.admission_sha256, args.ttl_seconds,
        places=len(places), source_evidence=evidence, clock_registry=artifacts["registry"],
    )
    n, a = json.loads(nav_plan), json.loads(adm_plan)
    require(n["source"] == a["source"] == evidence and n["population"] == a["residents"])
    require(n["native_sha256"] == args.navigation_sha256 and a["native_sha256"] == args.admission_sha256)
    require(hmac.compare_digest(sha(snapshot.read_bytes()), materialized))
    artifacts["navigation_review"] = sha(nav_plan)
    artifacts["admission_review"] = sha(adm_plan)
    report = {"schema": SCHEMA, "source_sha256": materialized,
              "population": n["population"], "navigation": n, "admission": a,
              "navigation_review_sha256": artifacts["navigation_review"],
              "admission_review_sha256": artifacts["admission_review"],
              "published": False, "shared_live_state": False, "world_state_migrated": False}
    if layout != LAYOUT:
        report["layout"] = layout
    if frozen_limits is not None:
        report["frozen_effective_capacity"] = frozen_limits
    require_cut_source(report)
    require_cut_layout(report)
    artifacts["source_evidence"] = evidence
    return report, artifacts


def reviewed_origin_bits(review):
    """The already reviewed admission origin is shared only at the input cut."""
    plan = review["admission"]
    seconds = plan["origin_seconds"]
    require(type(seconds) in (int, float) and 28800 <= seconds < (1 << 53))
    bits = struct.pack(">d", seconds).hex()
    if plan["scope"] == "neutral-clocked-admission-preflight-v1":
        require(type(seconds) is int)
    else:
        require(plan["scope"] == "neutral-clocked-admission-preflight-v2"
                and type(seconds) is float and not seconds.is_integer()
                and plan["origin_seconds_f64_be"] == bits)
    return bits


def initial_component_clock(run, path, component, review, work, status=None):
    """Reopen the authoritative typed member without advancing its clock."""
    bits = reviewed_origin_bits(review)
    if component == "navigation":
        result = status if status is not None else run("status", path)
        require(not result.returncode and not result.stderr and 0 < len(result.stdout) <= 1024*1024)
        head = result.stdout.split(b"\n", 2)
        profile, _ = require_cut_layout(review)
        require(len(head) == 3 and head[0] == f"scope\t{profile}".encode("ascii"))
        row = head[1].decode("ascii").split("\t")
        require(len(row) == 11 and row[:3] == ["cut", review["navigation"]["geometry"],
                                              str(review["population"])]
                and row[5] == str(review["navigation"]["ticks"])
                and struct.pack(">d", float(row[4])).hex() == bits)
        for name in review.get("frozen_effective_capacity", {}):
            prefix = f"limit\t{name}\t".encode("ascii")
            require([line for line in head[2].splitlines() if line.startswith(prefix)] == [prefix + b"0"])
        return
    require(component == "admission")
    if "frozen_effective_capacity" in review:
        result = run("bundle-catalogue", path)
        require(not result.returncode and not result.stderr and 0 < len(result.stdout) <= 1024*1024)
        for name in review["frozen_effective_capacity"]:
            prefix = f"place\t{name}\t".encode("ascii")
            rows = [row.split(b"\t") for row in result.stdout.splitlines() if row.startswith(prefix)]
            require(len(rows) == 1 and len(rows[0]) == 8 and rows[0][-1] == b"0")
    reopened = work / "initial-admission-clock.bin"
    result = run("bundle-restore-clock", path, reopened)
    require(not result.returncode and not result.stderr and not result.stdout)
    result = run("clock-origin", reopened)
    require(not result.returncode and not result.stderr and 0 < len(result.stdout) <= 1024)
    seen = json.loads(result.stdout)
    require(type(seen) is dict and type(seen.get("native_ticks")) is int
            and type(seen.get("revision")) is int
            and seen == {"scope": "neutral-admission-clock-origin-v1",
                         "origin_seconds_f64_be": bits, "committed_seconds_f64_be": bits,
                         "native_ticks": 0, "revision": 0})


def materialize(args, work, report, artifacts):
    native = NATIVE
    reader = runpy.run_path(str(HERE / "legacy-source-reader.py"))
    nav_path, adm_path = work / "navigation.seed", work / "admission.bundle"
    proof = artifacts["source_evidence"]
    profile, places = require_cut_layout(report)
    native["publish_projection"](
        artifacts["navigation"], args.navigation_bin, args.navigation_sha256, nav_path,
        profile=profile, navigation_plan_sha256=artifacts["navigation_review"],
        navigation_source_evidence=proof,
    )
    native["publish_projection"](
        artifacts["admission"], args.admission_bin, args.admission_sha256, adm_path,
        profile="neutral-admission-map", clock_ttl=args.ttl_seconds, clock_places=len(places),
        clock_plan_sha256=artifacts["admission_review"], clock_source_evidence=proof,
        clock_registry=artifacts["registry"],
    )
    raw = {}
    for name, path in zip(MEMBERS, (nav_path, adm_path), strict=True):
        original = reader["regular_input"](path, "typed native member", limit=MAX_PART)[0]
        with native["verified_linux_runner"](getattr(args, name + "_bin"),
                                             report[name]["native_sha256"]) as run:
            initial_component_clock(run, path, name, report, work)
        raw[name] = reader["regular_input"](path, "typed native member", limit=MAX_PART)[0]
        require(raw[name] == original)
    header = {"schema": "simumonde-neutral-world-cut-bundle-v1",
              "review_sha256": sha(wire(report)), "review": report,
              "members": {key:{"size_bytes": len(body), "sha256": sha(body)} for key,body in raw.items()}}
    encoded = wire(header)
    require(0 < len(encoded) <= MAX_HEADER)
    return (MAGIC + struct.pack("<III", len(encoded), *(len(raw[k]) for k in MEMBERS))
            + encoded + b"".join(raw[k] for k in MEMBERS))


def publish_new(destination, payload):
    """Exclusive publication, not authority to replace any live checkpoint."""
    NATIVE["publish_exact_neutral_file"](
        destination, payload, staging_prefix=".simumonde-neutral-cut-",
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    add_source_options(parser)
    parser.add_argument("--known-layout", choices=PROFILES, default=LAYOUT)
    parser.add_argument("--freeze-effective-capacity", action="store_true",
                        help="preserve recorded regional market closures in both typed members")
    for name in ("navigation", "admission"):
        parser.add_argument(f"--{name}-bin", type=Path)
        parser.add_argument(f"--{name}-sha256")
    parser.add_argument("--ttl-seconds", type=int)
    parser.add_argument("--verify-source-only", action="store_true",
                        help="review pinned bare or captured projections without any native engine")
    parser.add_argument("--expect-source-review-sha256",
                        help="refuse before invoking native tools if the exact source review differs")
    parser.add_argument("--publish", type=Path)
    parser.add_argument("--expect-review-sha256")
    args = parser.parse_args()
    try:
        require((args.publish is None) == (args.expect_review_sha256 is None))
        native_options = (args.navigation_bin, args.navigation_sha256, args.admission_bin,
                          args.admission_sha256, args.ttl_seconds)
        if args.verify_source_only:
            require(all(value is None for value in native_options)
                    and args.publish is None
                    and args.expect_source_review_sha256 is None)
        else:
            require(all(value is not None for value in native_options))
        if args.publish is not None:
            args.publish = args.publish.absolute()
            require(not os.path.lexists(args.publish)
                    and len(args.expect_review_sha256) == 64)
        with tempfile.TemporaryDirectory(prefix="simumonde-reviewed-cut-") as directory:
            work = Path(directory)
            if args.verify_source_only:
                layout, _, evidence, artifacts, frozen_limits = project_exact_cut(args, work)
                report = source_projection_review(layout, evidence, artifacts, frozen_limits)
            else:
                report, artifacts = prepare(args, work)
            if args.publish is not None:
                approved = sha(wire(report))
                require(hmac.compare_digest(approved, args.expect_review_sha256))
                wrapped = materialize(args, work, report, artifacts)
                try:
                    publish_new(args.publish, wrapped)
                except NATIVE["PublicationUncertain"]:
                    parser.exit(3, f"joint neutral cut acknowledgement uncertain; "
                                   f"bundle-sha256={sha(wrapped)} review-sha256={approved}\n")
                report = {"schema":"simumonde-neutral-world-cut-publication-v1", "bundle_sha256":sha(wrapped),
                          "review_sha256":approved,"published":True,"world_state_migrated":False,
                          "shared_live_state":False}
    except (OSError, ValueError, KeyError, TypeError, RecursionError, OverflowError, subprocess.SubprocessError):
        parser.exit(2, "joint neutral cut refused\n")
    sys.stdout.buffer.write(wire(report))


if __name__ == "__main__":
    main()
