#!/usr/bin/env python3
"""Evaluate or independently recheck a private inert SBML reference."""
import argparse
import base64
import hashlib
import json
from pathlib import Path
import stat

from inert_exchange import LIMIT, evaluate, parse, require, sbml, verify_rows

RECEIPT_LIMIT = 16384
SCHEMA = "simumonde-inert-sbml-receipt-v1"
SCOPE = "inert-mathematical-reference-only"


def canonical(value):
    return (json.dumps(value, ensure_ascii=True, sort_keys=True, separators=(",", ":"), allow_nan=False)+"\n").encode()


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def read(path, limit):
    details = path.lstat()
    require(stat.S_ISREG(details.st_mode) and details.st_size <= limit, "invalid input artifact")
    with path.open("rb") as stream:
        raw = stream.read(limit+1)
    require(0 < len(raw) <= limit, "empty or oversized artifact")
    return raw


def receipt(request, rows):
    case = parse(request)
    return {"schema": SCHEMA, "scope": SCOPE, "solver": "RoadRunner 2.11.0 CVODE",
            "request_base64": base64.b64encode(request).decode("ascii"),
            "request_sha256": digest(request), "generated_model_sha256": digest(sbml(case).encode()),
            "rows": [list(r) for r in rows], "reference_check": verify_rows(case, rows),
            "clinical_validation": False, "runtime_dependency_added": False}


def verify(raw):
    obj = json.loads(raw)
    require(isinstance(obj,dict) and set(obj)=={"schema","scope","solver","request_base64",
        "request_sha256","generated_model_sha256","rows","reference_check",
        "clinical_validation","runtime_dependency_added"}, "invalid receipt fields")
    require(isinstance(obj["request_base64"], str), "request is not encoded")
    request = base64.b64decode(obj["request_base64"], validate=True)
    require(canonical(receipt(request,obj["rows"])) == raw,
            "receipt does not match the inert request and independent arithmetic")
    return request,obj


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("run","verify","recompute"))
    parser.add_argument("file",type=Path)
    args = parser.parse_args()
    try:
        if args.action == "run":
            request = read(args.file,LIMIT)
            print(canonical(receipt(request, evaluate(parse(request)))).decode(), end="")
        else:
            raw = read(args.file,RECEIPT_LIMIT)
            request, previous = verify(raw)
            status = "numeric-receipt-valid-no-solver-executed"
            if args.action == "recompute":
                expected = receipt(request,evaluate(parse(request)))
                require(canonical(expected) == raw, "local solver did not exactly recompute the receipt")
                status = "local-exact-numeric-recomputation"
            print(canonical({"status":status,"scope":SCOPE,"result_sha256":digest(raw),
                             "compared_points":previous["reference_check"]["compared_points"]}).decode(),end="")
    except (OSError,ValueError,RuntimeError,ImportError) as error:
        parser.exit(2, f"inert reference refused: {error}\n")


if __name__ == "__main__":
    main()
