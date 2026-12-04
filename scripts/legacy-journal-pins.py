"""Compare private frozen-journal evidence pins, without printing or authenticating them."""

import json
import re

SCHEMA = "simumonde-legacy-journal-pins-v1"
MAX_PIN_BYTES = 4096
MAX_RECORDS_BY_MODE = {
    "verified_frozen_pair": (0, 63),
    "verified_predecessor_materialization": (1, 64),
    "verified_published_successor": (1, 64),
}
BASE_LABELS = {"base", "journal", "materialized"}
PIN_KEYS = {"schema", "evidence", "records", "sha256"}
HEX = re.compile(r"[0-9a-f]{64}")


def unique_object(items):
    result = {}
    for key, value in items:
        if key in result:
            raise ValueError("duplicate key")
        result[key] = value
    return result


def refuse_constant(_value):
    raise ValueError("nonfinite JSON value")


def valid_pin(value):
    if type(value) is not dict or set(value) != PIN_KEYS:
        return False
    if type(value["schema"]) is not str or value["schema"] != SCHEMA:
        return False
    mode = value["evidence"]
    if type(mode) is not str or mode not in MAX_RECORDS_BY_MODE:
        return False
    minimum, maximum = MAX_RECORDS_BY_MODE[mode]
    records = value["records"]
    if type(records) is not int or not minimum <= records <= maximum:
        return False
    labels = BASE_LABELS
    if mode != "verified_frozen_pair":
        labels = labels | {"intent"}
    if mode == "verified_published_successor":
        labels = labels | {"predecessor"}
    hashes = value["sha256"]
    return (type(hashes) is dict and set(hashes) == labels
            and all(type(hexdigest) is str and HEX.fullmatch(hexdigest) is not None
                    for hexdigest in hashes.values()))


def match_pins(raw: bytes, actual: dict) -> bool:
    """Check exact typed pins against previously verified evidence, or return False.

    Both sides must satisfy the schema. Contents are not printed, returned, or
    loaded from paths here. A matching pin is an equality check, not provenance
    or authentication; the caller must obtain and protect the reference pins.
    """
    if type(raw) is not bytes or not 0 < len(raw) <= MAX_PIN_BYTES:
        return False
    try:
        expected = json.loads(raw.decode("utf-8", errors="strict"),
                              object_pairs_hook=unique_object, parse_constant=refuse_constant)
        return valid_pin(expected) and valid_pin(actual) and expected == actual
    except (ValueError, RecursionError):
        return False
