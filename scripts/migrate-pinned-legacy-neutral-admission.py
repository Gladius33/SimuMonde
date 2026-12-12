#!/usr/bin/env python3
"""Publish a verified, single-venue or multi-venue native cut without overwriting existing files."""
import argparse
from pathlib import Path
import runpy
import subprocess
import sys

HERE = Path(__file__).resolve().parent


class QuietParser(argparse.ArgumentParser):
    def error(self, _message):
        self.exit(2, "admission handoff refused: invalid arguments\n")


def handoff(source, source_sha, native_bin, native_sha, destination, *, layout, place=None,
            map_places=None, journal=None, capture_pins=None, compaction=None, predecessor=None,
            clock_ttl=None, preflight=False, expect_plan=None, clock_preflight=False,
            expect_clock_plan=None, verify_clock_seed=False, clock_source_preflight=False,
            expect_clock_source_plan=None, clock_bundle=False, verify_clock_bundle=False,
            freeze_effective_capacity=False):
    if clock_source_preflight and clock_preflight:
        raise ValueError("select one clock review")
    if expect_clock_source_plan is not None and expect_clock_plan is not None:
        raise ValueError("select one reviewed clock plan")
    source_bound = clock_source_preflight or expect_clock_source_plan is not None
    clock_preflight = clock_preflight or clock_source_preflight
    if expect_clock_source_plan is not None:
        expect_clock_plan = expect_clock_source_plan
    source_evidence = {} if source_bound else None
    if freeze_effective_capacity and (
            not source_bound or clock_ttl is None or map_places is None
            or layout != "v0.4.126-base-full" or not clock_bundle):
        raise ValueError("effective capacity transfer requires the exact source-bound full clock bundle")
    if verify_clock_bundle and not clock_bundle:
        raise ValueError("use the bundle profile for bundle verification")
    if clock_bundle and (not source_bound or clock_ttl is None or layout != "v0.4.126-base-full"
                         or map_places is None or len(map_places) != 5):
        raise ValueError("a registry bundle requires the full source-bound five-venue clock profile")
    if (place is None) == (map_places is None):
        raise ValueError("select exactly one admission profile")
    if clock_ttl is not None and (map_places is None
                                  or type(clock_ttl) is not int or not 0 <= clock_ttl <= 86_400):
        raise ValueError("clocked migration requires a complete declared venue profile and an explicit TTL")
    if ((preflight or clock_preflight) != (destination is None)
            or (preflight and (clock_preflight or clock_ttl is not None))
            or (clock_preflight and clock_ttl is None)):
        raise ValueError("select a destination or exactly one appropriate preflight")
    if expect_plan is not None and (preflight or clock_preflight or clock_ttl is not None):
        raise ValueError("a reviewed plan requires an unclocked publication destination")
    if expect_clock_plan is not None and (destination is None or clock_ttl is None or expect_plan is not None):
        raise ValueError("a reviewed clock plan needs a clocked destination")
    if verify_clock_seed and clock_bundle:
        raise ValueError("use explicit bundle verification for a clock registry")
    if (verify_clock_seed or verify_clock_bundle) and (
            destination is None or expect_clock_plan is None or clock_ttl is None):
        raise ValueError("exact readback requires a receiving clocked checkpoint and a reviewed plan")
    exporter = runpy.run_path(str(HERE / "export-legacy-neutral-admission.py"))
    if map_places is not None:
        projection = exporter["export_map"](
            source, source_sha, layout=layout, places=map_places,
            journal=journal, capture_pins=capture_pins, compaction=compaction, predecessor=predecessor,
            evidence_out=source_evidence,
            freeze_effective_capacity=freeze_effective_capacity,
        )
        profile = "neutral-admission-map"
    else:
        selection = dict(layout=layout, place=place)
        if source_sha is not None:
            if any(path is not None for path in (journal, capture_pins, compaction, predecessor)):
                raise ValueError("bare mode must not be mixed with capture evidence")
            projection = exporter["export"](source, source_sha, **selection)
        else:
            projection = exporter["export_capture"](
                source, journal, capture_pins, compaction=compaction, predecessor=predecessor,
                **selection,
            )
        profile = "neutral-admission-venue"
    publication = runpy.run_path(str(HERE / "pinned-native-publication.py"))
    registry = exporter["full_registry_manifest"]() if clock_bundle else None
    clock_places = len(map_places) if clock_ttl is not None else None
    if clock_preflight:
        return publication["preflight_clock_admission"](projection, native_bin, native_sha, clock_ttl,
                                                      places=clock_places, source_evidence=source_evidence,
                                                      clock_registry=registry)
    if preflight:
        return publication["preflight_admission"](projection, native_bin, native_sha, profile=profile)
    if verify_clock_seed or verify_clock_bundle:
        return publication["verify_clock_admission_seed"](
            projection, native_bin, native_sha, destination, ttl=clock_ttl, places=clock_places,
            plan_sha=expect_clock_plan, source_evidence=source_evidence, clock_registry=registry,
        )
    return publication["publish_projection"](projection, native_bin, native_sha, destination,
                                               profile=profile, clock_ttl=clock_ttl,
                                               admission_plan_sha256=expect_plan,
                                               clock_plan_sha256=expect_clock_plan, clock_places=clock_places,
                                               clock_source_evidence=source_evidence, clock_registry=registry)


def main():
    parser = QuietParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("destination", nargs="?", type=Path)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--preflight", action="store_true", help="validate a native seed without a published file or clock")
    mode.add_argument("--clock-preflight", action="store_true",
                      help="validate the clocked map phase at an explicit TTL without any publication or advancement")
    mode.add_argument("--clock-source-preflight", action="store_true",
                      help="review the exact verified source bytes as well as the clocked projection")
    mode.add_argument("--verify-clock-seed", action="store_true",
                      help="read an already published checkpoint and require the exact reviewed fresh clocked map")
    mode.add_argument("--verify-clock-bundle", action="store_true",
                      help="verify the exact reviewed clock and registry bundle without modifying it")
    parser.add_argument("--expect-plan-sha256", metavar="REVIEWED_PREFLIGHT_SHA256",
                        help="require the exact typed plan before publishing an unclocked seed")
    parser.add_argument("--expect-clock-plan-sha256", metavar="REVIEWED_CLOCK_PREFLIGHT_SHA256",
                        help="require the exact typed clock plan before publishing the clocked seed")
    parser.add_argument("--expect-clock-source-plan-sha256", metavar="REVIEWED_CLOCK_SOURCE_PLAN_SHA256",
                        help="require the reviewed source-bound clock plan before publishing or verifying")
    parser.add_argument("--known-layout", required=True, choices=["v0.4.126-base", "v0.4.126-base-full"])
    profile = parser.add_mutually_exclusive_group(required=True)
    profile.add_argument("--place", choices=["market", "clinic"])
    profile.add_argument("--map-place", choices=["market", "clinic", "farm", "homes", "depot"], action="append")
    parser.add_argument("--clock-ttl", type=int, metavar="SECONDS",
                        help="publish a fresh clock and the declared native venues in one checkpoint")
    parser.add_argument("--freeze-effective-capacity", action="store_true",
                        help="preserve the effective admission cap of recorded suspended venues")
    parser.add_argument("--clock-bundle", action="store_true",
                        help="include the full place registry in the source-bound clock review or bundle")
    trust = parser.add_mutually_exclusive_group(required=True)
    trust.add_argument("--source-sha256", metavar="TRUSTED_SOURCE_SHA256")
    trust.add_argument("--capture-pins", type=Path, metavar="TRUSTED_CAPTURE_PINS")
    parser.add_argument("--legacy-journal", type=Path, metavar="BASE.journal")
    parser.add_argument("--legacy-compaction-intent", type=Path, metavar="BASE.compact")
    parser.add_argument("--legacy-compaction-predecessor", type=Path, metavar="COPIED_BASE")
    parser.add_argument("--native-bin", type=Path, required=True)
    parser.add_argument("--native-sha256", required=True, metavar="TRUSTED_NATIVE_SHA256")
    args = parser.parse_args()
    try:
        result = handoff(
            args.source, args.source_sha256, args.native_bin, args.native_sha256, args.destination,
            layout=args.known_layout, place=args.place, map_places=args.map_place,
            journal=args.legacy_journal,
            capture_pins=args.capture_pins, compaction=args.legacy_compaction_intent,
            predecessor=args.legacy_compaction_predecessor, clock_ttl=args.clock_ttl,
            preflight=args.preflight, expect_plan=args.expect_plan_sha256, clock_preflight=args.clock_preflight,
            expect_clock_plan=args.expect_clock_plan_sha256, verify_clock_seed=args.verify_clock_seed,
            clock_source_preflight=args.clock_source_preflight,
            expect_clock_source_plan=args.expect_clock_source_plan_sha256,
            clock_bundle=args.clock_bundle or args.verify_clock_bundle,
            verify_clock_bundle=args.verify_clock_bundle,
            freeze_effective_capacity=args.freeze_effective_capacity,
        )
    except (OSError, ValueError, KeyError, TypeError, RecursionError, OverflowError, subprocess.SubprocessError):
        print("admission handoff refused: trusted inputs or exclusive publication did not verify",
              file=sys.stderr)
        return 2
    sys.stdout.buffer.write(result)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
