"""Test a source-tuned curvature on a different pinned mouse control cohort."""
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
from growth_frozen_decay import AnimalSplit, transfer


def llc_splits(subjects):
    result = []
    for _, points in sorted(subjects.items()):
        prefix = points[:FIT_POINTS]
        if len(points) <= FIT_POINTS:
            continue
        later = tuple(p for p in points[FIT_POINTS:] if p[0] - prefix[-1][0] <= MAX_FUTURE_DAYS)
        if later:
            result.append(AnimalSplit(tuple(prefix), later))
    return tuple(result)


def vehicle_splits(controls):
    result = []
    for _, points in controls:
        reason, prefix, later = select_points(points)
        if reason is None:
            result.append(AnimalSplit(tuple(prefix), tuple(later)))
    return tuple(result)


def audit(llc_source, ebos_source):
    a = llc_splits(read_reference(llc_source))
    b = vehicle_splits(organize_controls(read_controls(ebos_source)))
    return {
        "schema": "simumonde-offline-frozen-growth-transfer-v1",
        "scope": "retrospective-animal-control-volumes-only",
        "sources": {"llc": {"doi": REFERENCE_DOI, "sha256": REFERENCE_SHA256},
                    "ebos_vehicle": {"doi": DOI, "sha256": SHA256}},
        "fit_points_per_animal": FIT_POINTS,
        "max_observed_followup_day": MAX_FUTURE_DAYS,
        "directions": {"llc_to_ebos_vehicle": transfer(a, b), "ebos_vehicle_to_llc": transfer(b, a)},
        "new_prospective_validation": False,
        "model_selected_for_api": False,
        "includes_intervention_results": False,
        "clinical_validation": False,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--llc", required=True, type=Path)
    parser.add_argument("--ebos", required=True, type=Path)
    args = parser.parse_args()
    try:
        report = audit(args.llc, args.ebos)
    except (OSError, ValueError, UnicodeError, csv.Error, ET.ParseError, zipfile.BadZipFile):
        parser.exit(2, "frozen growth transfer refused; both exact pinned sources are required\n")
    print(json.dumps(report, sort_keys=True, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
