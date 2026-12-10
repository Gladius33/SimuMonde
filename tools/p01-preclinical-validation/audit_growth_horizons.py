"""Compare actual matched followup in the two pinned animal cohorts offline."""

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
from growth_horizons import matched_horizons


def cohort(rows, doi, pin):
    groups = {}
    for row in rows:
        groups.setdefault(row.group, []).append(row)
    return {
        "doi": doi, "sha256": pin, "eligible_animals": len(rows),
        "pooled": matched_horizons(rows),
        "by_experiment": {key: matched_horizons(value) for key, value in sorted(groups.items())},
    }


def audit(llc_source, ebos_source):
    return {
        "schema": "simumonde-offline-matched-growth-horizons-v1",
        "scope": "animal-primary-growth-observations-only",
        "fit_observations_per_animal": FIT_POINTS,
        "clinical_validation": False,
        "includes_intervention_results": False,
        "selected_model": None,
        "cohorts": {
            "llc": cohort(llc_rows(read_reference(llc_source)), REFERENCE_DOI, REFERENCE_SHA256),
            "ebos_vehicle": cohort(ebos_rows(organize_controls(read_controls(ebos_source))), DOI, SHA256),
        },
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--llc", required=True, type=Path)
    parser.add_argument("--ebos", required=True, type=Path)
    args = parser.parse_args()
    try:
        report = audit(args.llc, args.ebos)
    except (OSError, ValueError, UnicodeError, csv.Error, ET.ParseError, zipfile.BadZipFile):
        parser.exit(2, "matched growth audit refused; use both exact pinned public source files\n")
    print(json.dumps(report, sort_keys=True, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
