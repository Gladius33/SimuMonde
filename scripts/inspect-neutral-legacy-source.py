#!/usr/bin/env python3
"""Read the legacy source envelope without loading an economy importer or a native engine."""
import argparse
import json
from pathlib import Path
import runpy

READER = runpy.run_path(str(Path(__file__).resolve().with_name("legacy-source-reader.py")))


EARLY = {
    "candidate_stationary_navigation_check": "stationary-navigation-only",
    "candidate_v2_reader_motion_check": "v2-reader-motion-only",
    "candidate_v2_reader_road_cut": "v2-reader-road-cut-only",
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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("--browser-slot-value", action="store_true")
    parser.add_argument("--neutral-next-check", action="store_true",
                        help="report the next bounded check, not a migration or compatibility proof")
    args = parser.parse_args()
    code, report = READER["historical_classification"](args.source, args.browser_slot_value)
    if args.neutral_next_check:
        report = neutral_next_check(report)
    print(json.dumps(report, sort_keys=True, ensure_ascii=True, separators=(",", ":")))
    return code


if __name__ == "__main__":
    raise SystemExit(main())
