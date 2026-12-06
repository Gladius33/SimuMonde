#!/usr/bin/env python3
"""Translate an authored fictional Topp request to its dedicated local Rust contract."""
import argparse
from decimal import Decimal
import hashlib
import json
from pathlib import Path
import re
import sys

LIMIT = 8192
SCHEMA = "simumonde-topp-reference-json-v1"
CLOCK = "topp-source-model-day"
DECIMAL = re.compile(r"(?:0|[1-9][0-9]{0,3})(?:\.[0-9]{1,6})?")
HASH = re.compile(r"[a-f0-9]{64}")


def require(ok, message):
    if not ok:
        raise ValueError(message)


def sha(body):
    return hashlib.sha256(body).hexdigest()


def unique(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, "duplicate JSON key")
        result[key] = value
    return result


def nonstandard(_):
    raise ValueError("nonfinite JSON value")


def bounded(value, low, high):
    require(type(value) is str and DECIMAL.fullmatch(value) and low <= Decimal(value) <= high,
            "state values must be bounded decimal strings")
    return value


def compile_request(raw):
    require(type(raw) is bytes and 0 < len(raw) <= LIMIT, "invalid document size")
    record = json.loads(raw.decode("utf-8"), object_pairs_hook=unique, parse_constant=nonstandard)
    require(type(record) is dict and set(record) == {"schema", "clock", "synthetic_initial",
            "sensitivity_factor", "compare_after", "sample_model_day"}, "unexpected request fields")
    require(record["schema"] == SCHEMA and record["clock"] == CLOCK, "expected the dedicated source-day contract")
    state = record["synthetic_initial"]
    require(type(state) is dict and set(state) == {"glucose_mg_dl", "insulin_uu_ml", "beta_cell_mass_mg"},
            "expected three synthetic subsystem values")
    g = bounded(state["glucose_mg_dl"], 1, 1000)
    i = bounded(state["insulin_uu_ml"], 0, 100)
    b = bounded(state["beta_cell_mass_mg"], 1, 1000)
    si = bounded(record["sensitivity_factor"], Decimal(".1"), 1)
    grid = record["sample_model_day"]
    cut = record["compare_after"]
    require(type(grid) is list and 3 <= len(grid) <= 16 and
            all(type(t) is int and 0 <= t <= 365 for t in grid) and grid[0] == 0 and
            all(a < b for a, b in zip(grid, grid[1:])) and type(cut) is int and cut in grid[1:-1],
            "event must follow a noninitial, nonfinal source-day sample")
    lines = ["simumonde-topp-reference-v1", f"clock\t{CLOCK}", f"synthetic-initial\t{g}\t{i}\t{b}",
             f"sensitivity-factor\t{si}", f"compare-after\t{cut}"]
    lines.extend(f"sample-model-day\t{day}" for day in grid)
    return ("\n".join(lines) + "\n").encode("ascii")


def document(path, expected=None):
    require(path.is_file(), "expected a local JSON file")
    with path.open("rb") as source:
        raw = source.read(LIMIT + 1)
    if expected is not None:
        require(HASH.fullmatch(expected) and sha(raw) == expected, "document does not match the trusted digest")
    return raw, compile_request(raw)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("compile",))
    parser.add_argument("document", type=Path)
    parser.add_argument("--document-sha256")
    args = parser.parse_args()
    try:
        _, request = document(args.document, args.document_sha256)
    except (OSError, ValueError, TypeError, RecursionError) as error:
        parser.exit(2, f"Topp JSON refused: {error}\n")
    sys.stdout.buffer.write(request)


if __name__ == "__main__":
    main()
