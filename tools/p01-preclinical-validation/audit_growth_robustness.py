"""Cross-check paired errors on the two pinned animal-control datasets offline."""

import argparse
import csv
import json
from pathlib import Path
import xml.etree.ElementTree as ET
import zipfile

from audit_ebos import organize_controls
from audit_growth_transfer import ebos_rows, llc_rows
from audit_llc import REFERENCE_DOI, REFERENCE_SHA256, read_reference
from ebos_sheet import DOI, SHA256, read_controls
from growth_models import FIT_POINTS
from growth_robustness import checked_rows, omission_envelope, pairwise_agreement


def exact_shared_schedules(left, right):
    def group(rows):
        grouped = {}
        for row in checked_rows(rows):
            grouped.setdefault(row.horizons, []).append(row)
        return grouped

    a, b = group(left), group(right)
    matching = sorted(a.keys() & b.keys())
    return {
        "shared": [{"exact_observed_days": list(days), "llc": pairwise_agreement(a[days]),
                    "ebos_vehicle": pairwise_agreement(b[days])} for days in matching],
        "llc_animals_without_a_matching_schedule": sum(len(a[d]) for d in a.keys() - b.keys()),
        "ebos_animals_without_a_matching_schedule": sum(len(b[d]) for d in b.keys() - a.keys()),
    }


def audit(llc_source, ebos_source):
    a = llc_rows(read_reference(llc_source))
    b = ebos_rows(organize_controls(read_controls(ebos_source)))
    if not a or not b:
        raise ValueError("two nonempty pinned cohorts required")
    cohorts = {}
    for key, rows, doi, pin in (("llc", a, REFERENCE_DOI, REFERENCE_SHA256),
                                ("ebos_vehicle", b, DOI, SHA256)):
        cohorts[key] = {"doi": doi, "sha256": pin, "paired_errors": pairwise_agreement(rows),
                        "omissions": omission_envelope(rows)}
    return {"schema": "simumonde-offline-growth-robustness-v1",
            "scope": "animal-primary-growth-observations-only",
            "fit_observations_per_animal": FIT_POINTS, "cohorts": cohorts,
            "exact_schedule_groups": exact_shared_schedules(a, b),
            "estimates_population_uncertainty": False,
            "includes_intervention_results": False, "clinical_validation": False,
            "selected_model": None}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--llc", required=True, type=Path)
    parser.add_argument("--ebos", required=True, type=Path)
    args = parser.parse_args()
    try:
        report = audit(args.llc, args.ebos)
    except (OSError, ValueError, UnicodeError, csv.Error, ET.ParseError, zipfile.BadZipFile):
        parser.exit(2, "growth robustness audit refused; use both exact pinned public source files\n")
    print(json.dumps(report, sort_keys=True, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
