"""Compare empirical error envelopes on two exact, separate animal datasets."""
import argparse
import csv
import json
from pathlib import Path
import xml.etree.ElementTree as ET
import zipfile

from audit_ebos import organize_controls, select_points
from audit_llc import MAX_FUTURE_DAYS, REFERENCE_DOI, REFERENCE_SHA256, read_reference
from ebos_sheet import DOI, SHA256, read_controls
from growth_models import FIT_POINTS
from growth_transfer import (day_specific_transfer, evaluate_transfer,
                             schedule_specific_transfer, subject_errors)


def llc_rows(subjects):
    rows = []
    for _, points in sorted(subjects.items()):
        prefix = points[:FIT_POINTS]
        if len(points) <= FIT_POINTS:
            continue
        later = tuple(item for item in points[FIT_POINTS:]
                      if item[0] - prefix[-1][0] <= MAX_FUTURE_DAYS)
        if later:
            rows.append(subject_errors("llc-original", prefix, later))
    return rows


def ebos_rows(controls):
    rows = []
    for study, samples in controls:
        reason, prefix, later = select_points(samples)
        if reason is None:
            rows.append(subject_errors(study, prefix, later))
    return rows


def _direction(source, target, aligned):
    report = evaluate_transfer(source, target)
    if aligned:
        report["same_day"] = day_specific_transfer(source, target)
        report["same_observed_schedule"] = schedule_specific_transfer(source, target)
    return report


def audit(llc_source, ebos_source, *, aligned=False):
    llc = llc_rows(read_reference(llc_source))
    ebos = ebos_rows(organize_controls(read_controls(ebos_source)))
    return {
        "schema": "simumonde-offline-growth-transfer-audit-v" + ("2" if aligned else "1"),
        "scope": "animal-primary-growth-observations-only",
        "fit_observations_per_animal": FIT_POINTS,
        "max_observed_days_after_fit": MAX_FUTURE_DAYS,
        "rank_rule": "ceil(9*(n+1)/10) of source animal maxima",
        "guarantees_target_coverage": False,
        "clinical_validation": False,
        "includes_intervention_results": False,
        "cohorts": {
            "llc": {"doi": REFERENCE_DOI, "sha256": REFERENCE_SHA256, "eligible_animals": len(llc)},
            "ebos_vehicle": {"doi": DOI, "sha256": SHA256, "eligible_animals": len(ebos)},
        },
        "llc_to_ebos_vehicle": _direction(llc, ebos, aligned),
        "ebos_vehicle_to_llc": _direction(ebos, llc, aligned),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--llc", required=True, type=Path)
    parser.add_argument("--ebos", required=True, type=Path)
    parser.add_argument("--align-observed-horizons", action="store_true",
                        help="include same-day and exact-schedule empirical diagnostics")
    args = parser.parse_args()
    try:
        report = audit(args.llc, args.ebos, aligned=args.align_observed_horizons)
    except (OSError, ValueError, UnicodeError, csv.Error, ET.ParseError, zipfile.BadZipFile):
        parser.exit(2, "growth transfer audit refused; use both exact pinned public source files\n")
    print(json.dumps(report, sort_keys=True, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
