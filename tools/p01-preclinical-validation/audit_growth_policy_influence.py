"""Offline sensitivity audit of transferred curvature on two pinned animal cohorts."""

import argparse
import csv
import json
from pathlib import Path
import xml.etree.ElementTree as ET
import zipfile

from audit_growth_frozen_decay import llc_splits, vehicle_splits
from audit_ebos import organize_controls
from audit_llc import REFERENCE_DOI, REFERENCE_SHA256, read_reference
from ebos_sheet import DOI, SHA256, read_controls
from growth_policy_influence import source_omission_policies, target_policy_envelope


def audit(llc_source, ebos_source):
    a = llc_splits(read_reference(llc_source))
    b = vehicle_splits(organize_controls(read_controls(ebos_source)))
    directions = {}
    for name, source, target in (("llc_to_ebos_vehicle", a, b), ("ebos_vehicle_to_llc", b, a)):
        policy = source_omission_policies(source)
        directions[name] = {"source": policy, "target": target_policy_envelope(target, policy)}
    return {
        "schema": "simumonde-offline-growth-policy-influence-v1",
        "scope": "retrospective-animal-control-volumes-only",
        "sources": {"llc": {"doi": REFERENCE_DOI, "sha256": REFERENCE_SHA256},
                    "ebos_vehicle": {"doi": DOI, "sha256": SHA256}},
        "directions": directions,
        "new_prospective_validation": False,
        "interval_is_confidence_interval": False,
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
        parser.exit(2, "growth policy influence refused; both exact pinned sources are required\n")
    print(json.dumps(report, sort_keys=True, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
