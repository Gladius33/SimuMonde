"""Refuse quantitative comparisons when the observed and model protocols differ."""
import argparse
from dataclasses import asdict
import json
from pathlib import Path
import xml.etree.ElementTree as ET
import zipfile

from incretins_protocol_inventory import Event, inventory
from incretins_reference import ARCHIVE_SHA256, SOURCE_SHA256, read_source, require

MODELING_ARTICLE = "10.1002/psp4.12520"
OBSERVED_PRIMARY = "29654643"  # Aggregate publication, not participant data.


def mismatches(native, expected):
    def keyed(rows):
        result = {}
        for row in rows:
            require(type(row) is Event and row.name not in result and row.start >= 0
                    and (row.duration is None or row.duration > 0))
            result[row.name] = row
        return result

    a, b = keyed(native), keyed(expected)
    outcome = []
    for key in sorted(a.keys() | b.keys()):
        if key not in a:
            outcome.append({"event":key,"reason":"expected-active-event-missing"})
        elif key not in b:
            outcome.append({"event":key,"reason":"additional-active-event"})
        else:
            for field in ("start","duration"):
                observed, described = getattr(a[key],field), getattr(b[key],field)
                if observed != described:
                    outcome.append({"event":key,"reason":f"{field}-mismatch",
                                    "model_minutes":observed,"comparator_minutes":described})
    return outcome


def paper_cases(native):
    # Figure 6 caption: only one hormone infusion per panel, relative to oral
    # reference. No direct comparison with later OGTT/arginine protocols.
    panels = {}
    for panel, ligand in (("figure-6a","infuse-glp1"),("figure-6b","infuse-gip")):
        errors = mismatches(native,(Event(ligand,20,360),))
        panels[panel] = {"reference_doi":MODELING_ARTICLE,
                         "reference_kind":"author-simulated-figure",
                         "protocol_alignment":"mismatch" if errors else "timing-only-match",
                         "reasons":errors}
    return panels


def evaluate(raw):
    anchor, events, disabled = inventory(raw)
    panels = paper_cases(events)
    require(all(x["protocol_alignment"] == "mismatch" for x in panels.values()))
    return {
        "schema":"simumonde-incretins-protocol-compatibility-v1",
        "source_sha256":SOURCE_SHA256,"archive_sha256":ARCHIVE_SHA256,
        "clock":{"unit":"min","origin":"oral-reference-event-relative",
                 "reference_model_minute":anchor,"event_list":[asdict(e) for e in events]},
        "disabled_events":disabled,
        "author_figure_comparisons":panels,
        "associated_study":{"pubmed_id":OBSERVED_PRIMARY,
                            "relationship":"used-in-model-publication-evaluation",
                            "independent_external_validation":False},
        "numeric_fitting_or_comparison_performed":False,
        "individual_data_used":False,"clinical_validation":False,"release_authorized":False,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--operator-model-archive",required=True,type=Path)
    args = parser.parse_args()
    try:
        result = evaluate(read_source(args.operator_model_archive))
    except (OSError,ValueError,TypeError,KeyError,ET.ParseError,zipfile.BadZipFile):
        parser.exit(2,"pinned-incretins-protocol-refused\n")
    print(json.dumps(result,sort_keys=True,allow_nan=False))


if __name__ == "__main__":
    main()
