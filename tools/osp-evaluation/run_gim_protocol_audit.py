"""Show why the stock GIM event is not the author or external study protocol."""
import argparse
import json
from pathlib import Path
import xml.etree.ElementTree as ET

from gim_author_table import OVERLAY_PINS, TABLE_SHA256
from gim_profile_event import derive
from gim_protocol_provenance import (
    AUTHOR_SCRIPT_PIN, AUTHOR_SOURCE_REVISION, BORGHI, STOCK,
    compare, identify_author_script, inspect_fields, inspect_stock, readout_contract,
)
from gim_sealed_reference import SOURCE_PIN, require


def audit(model, table, author_script):
    stock, base = inspect_stock(model)
    author = identify_author_script(author_script)
    arms = {}
    for profile in OVERLAY_PINS:
        models, _ = derive(stock, table, profile)
        arms[profile] = {arm: inspect_fields(raw, arm == "event") for arm, raw in models.items()}
    for p in arms.values():
        require(p["control"] == base and p["event"] == {**base, "stock_oral_event_active": True})
    return {
        "schema": "simumonde-gim-reference-protocol-audit-v2",
        "scope": "protocol-identity-matrix-and-sampling-site-only",
        "source_sha256": SOURCE_PIN, "workbook_sha256": TABLE_SHA256,
        "author_script_sha256": AUTHOR_SCRIPT_PIN, "author_source_revision": AUTHOR_SOURCE_REVISION,
        "stock_profiles": arms,
        "comparators": {"author-script-ogtt": compare(STOCK, author),
                        "borghi-1984-pmid-6390086": compare(STOCK, BORGHI)},
        "readout_contracts": {"stock": readout_contract(STOCK),
                              "author-script-ogtt": readout_contract(author),
                              "borghi-1984-pmid-6390086": readout_contract(BORGHI)},
        "observations_ingested": False, "absolute_model_mass_calculated": False,
        "clinical_validation": False, "release_authorized": False,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--operator-model-reference", required=True, type=Path)
    parser.add_argument("--operator-parameter-table", required=True, type=Path)
    parser.add_argument("--operator-author-script", required=True, type=Path)
    parser.add_argument("--require-comparable", choices=["author-script-ogtt", "borghi-1984-pmid-6390086"])
    a = parser.parse_args()
    try:
        result = audit(a.operator_model_reference, a.operator_parameter_table, a.operator_author_script)
    except (OSError, ImportError, IndexError, KeyError, TypeError, ValueError, ET.ParseError):
        parser.exit(2, "pinned-gim-protocol-provenance-refused\n")
    print(json.dumps(result, sort_keys=True, allow_nan=False))
    if a.require_comparable and not result["comparators"][a.require_comparable]["permission_to_compare_trajectories"]:
        # Even matched protocol metadata would not approve scientific use.
        raise SystemExit(3)


if __name__ == "__main__":
    main()
