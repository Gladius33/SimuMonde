#!/usr/bin/env python3
"""Read the legacy source envelope without loading an economy importer or a native engine."""
import argparse
import json
from pathlib import Path
import runpy
import subprocess

READER = runpy.run_path(str(Path(__file__).resolve().with_name("legacy-source-reader.py")))


EARLY = {
    "candidate_stationary_navigation_check": "stationary-navigation-only",
    "candidate_v2_reader_motion_check": "v2-reader-motion-only",
    "candidate_v2_reader_road_cut": "v2-reader-road-cut-only",
    "candidate_v2_reader_road_admission_cut": "v2-reader-road-and-admission-cut-only",
}


def neutral_next_check(report):
    """Fixed routing hints; they confer neither source trust nor compatibility."""
    disposition = report["disposition"]
    kind = report["format"]
    if disposition == "refused":
        route = "no-neutral-path-selected"
    elif report.get("declared_browser_slot"):
        route = "browser-value-needs-separate-source-review"
    elif disposition == "pending_compaction":
        route = "frozen-compaction-companions-need-exact-replay-evidence"
    elif disposition == "requires_verified_replay":
        route = "frozen-journal-needs-exact-replay-evidence"
    elif disposition == "requires_base_and_verified_replay":
        route = "journal-fragment-needs-original-base"
    elif disposition == "receipt_handoff_unsupported":
        route = "historical-receipts-have-no-native-handoff"
    elif "unrecognized-historical-world-field" in report.get("neutral_projection_blockers", ()):
        route = "unrecognized-world-structure-refused-for-neutral-projection"
    elif report.get("neutral_projection_blockers"):
        route = "historical-domain-state-refused-for-neutral-projection"
    elif kind == "legacy_world_v3" and disposition == "candidate_typed_compatibility_check":
        route = "exact-v3-neutral-cut-review"
    elif disposition in EARLY:
        route = EARLY[disposition]
    else:
        route = "no-neutral-path-selected"
    return {
        "schema": "simumonde-neutral-legacy-source-triage-v1",
        "envelope": report,
        "next_check": route,
        "requires_independent_source_evidence": True,
        "source_authority_verified": False,
        "native_compatibility_verified": False,
        "full_world_import": False,
    }


def pinned_v3_next_check(path, source_pin):
    code, envelope = READER["historical_classification"](path, expect_input_sha256=source_pin)
    report = neutral_next_check(envelope)
    eligible = code == 0 and report["next_check"] == "exact-v3-neutral-cut-review"
    report["pinned_bare_v3_candidate"] = eligible
    return (0 if eligible else 2), report


def pinned_social_next_check(path, source_pin):
    """Report a bounded, pinned source-shape decision; make no compatibility claim."""
    report = {
        "schema": "simumonde-social-legacy-source-triage-v1",
        "source_sha256_verified": False,
        "source_authority_verified": False,
        "native_compatibility_verified": False,
        "publishes_state": False,
        "full_world_import": False,
        "disposition": "refused-source",
    }
    try:
        raw, _ = READER["captured_native_source"](path, None, None, None, base_pin=source_pin)
    except (OSError, ValueError, KeyError, TypeError, RecursionError, subprocess.SubprocessError):
        return 2, report
    report.update(source_sha256_verified=True, disposition="unsupported-social-projection")
    social = runpy.run_path(str(Path(__file__).resolve().with_name("migrate-pinned-legacy-social.py")))
    selected = social["select_household_projection"](raw)
    if selected is None:
        return 2, report
    profile, pin, residents, rate_bits, paused = selected
    report.update(
        disposition="candidate-social-native-review",
        source_sha256=source_pin,
        profile=profile,
        projection_sha256=pin,
        residents=residents,
        requires_direct_trip_opt_in=(profile == social["DIRECT_PROFILE"]),
        requires_direct_home_return_opt_in=(profile == social["HOME_PROFILE"]),
        requires_direct_home_rest_energy_opt_in=(profile == social["REST_PROFILE"]),
        requires_mixed_household_journeys_opt_in=(profile == social["MIXED_PROFILE"]),
        household_bonds_defaulted=("householdTrust" not in READER["parse_save"](raw)),
        review_tool="migrate-pinned-legacy-social.py",
        **({"requires_routed_social_trip_opt_in": True} if profile == social["ROUTED_PROFILE"] else {}),
        **({"requires_routed_home_rest_energy_opt_in": True} if profile == social["ROUTED_HOME_PROFILE"] else {}),
        **({"requires_closed_road_home_rest_energy_opt_in": True} if profile == social["CLOSED_HOME_PROFILE"] else {}),
        **({"requires_base_closed_road_admission_opt_in": True} if profile == social["BASE_CLOSED_HOME_PROFILE"] else {}),
        **({"requires_base_home_admission_opt_in": True} if profile == social["BASE_HOME_PROFILE"] else {}),
        **({"requires_saved_pause_opt_in": True} if paused else {}),
        **({"requires_saved_playback_opt_in": True, "playback_rate_f64_be": rate_bits} if rate_bits else {}),
    )
    return 0, report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("--browser-slot-value", action="store_true")
    parser.add_argument("--neutral-next-check", action="store_true",
                        help="report the next bounded check, not a migration or compatibility proof")
    parser.add_argument("--social-source-sha256",
                        help="select a candidate household review from a pinned bare v3 source")
    parser.add_argument("--require-v3-candidate", metavar="SHA256",
                        help="fail unless these exact bytes can enter bare v3 neutral preflight")
    args = parser.parse_args()
    if args.require_v3_candidate is not None and (
            args.browser_slot_value or args.neutral_next_check or args.social_source_sha256 is not None):
        parser.error("--require-v3-candidate is a separate pinned mode")
    if args.social_source_sha256 is not None:
        if args.browser_slot_value or args.neutral_next_check:
            parser.error("--social-source-sha256 cannot be combined with envelope or browser routing")
        code, report = pinned_social_next_check(args.source, args.social_source_sha256)
    elif args.require_v3_candidate is not None:
        code, report = pinned_v3_next_check(args.source, args.require_v3_candidate)
    else:
        code, report = READER["historical_classification"](args.source, args.browser_slot_value)
        if args.neutral_next_check:
            report = neutral_next_check(report)
    print(json.dumps(report, sort_keys=True, ensure_ascii=True, separators=(",", ":")))
    return code


if __name__ == "__main__":
    raise SystemExit(main())
