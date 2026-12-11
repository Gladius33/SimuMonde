#!/usr/bin/env python3
"""Compare already supported fictional study routes, never patient outcomes."""
import argparse
import hashlib
import hmac
import importlib.util
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import zipfile

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("_p01_document", HERE / "local-experiment-json.py")
DOC = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(DOC)
PROVIDERS = ("pulse-4.4.0", "biogears-8.2.0")
SCHEMA = "simumonde-fictional-provider-study-v1"
PLAN = "simumonde-fictional-provider-study-plan-v1"
MODELS = {"quiet-respiratory-grid-v1", "shared-exercise-v1"}


def provider_batches(raw):
    """Project the same authored cases into both existing, independent lanes."""
    study = DOC.bounded_batch_record(raw, DOC.LIMIT)
    DOC.require(set(study) == {"schema", "cases"} and study["schema"] == SCHEMA,
                "expected one canonical fictional two-provider study")
    cases = study["cases"]
    DOC.require(type(cases) is list and 2 <= len(cases) <= 4, "expected two to four cases")
    for row in cases:
        DOC.require(type(row) is dict and set(row) == {"label", "experiment"}, "invalid fictional case")
        c = row["experiment"]
        DOC.require(type(c) is dict and not ({"schema", "engine"} & set(c))
                    and c.get("model") in MODELS, "the case must select a jointly declared fictional model")
    lanes = {}
    for provider in PROVIDERS:
        lane = DOC.canonical_batch({"schema": DOC.BATCH_SCHEMA, "engine": provider,
            "cases": [{"label": row["label"], "experiment": {**row["experiment"],
                       "schema": DOC.SCHEMA, "engine": provider}} for row in cases]})
        DOC.batch_jobs(lane)
        lanes[provider] = lane
    return lanes


def review(args, raw, lanes):
    quiet = {key: None for key in DOC.OPERATORS}
    plans = []
    for provider in PROVIDERS:
        checked = DOC.preflight_batch(SimpleNamespace(**kit_settings(args), **quiet), lanes[provider])
        DOC.require(checked["engine"] == provider and checked["native_executed"] is False,
                    "provider preflight did not stay inert")
        plans.append(checked)
    DOC.require(plans[0]["installation"] == plans[1]["installation"],
                "both lanes must use the exact same verified kit")
    DOC.require([x["route"] for x in plans[0]["cases"]] == [x["route"] for x in plans[1]["cases"]],
                "the installed providers did not agree on the route of every authored case")
    return {"schema": PLAN, "document_sha256": DOC.digest(raw),
            "lanes": plans, "state_coupling": False, "native_executed": False,
            "clinical_validation": False, "delivery_authorized": False}


def kit_settings(args):
    return {k: getattr(args,k) for k in ("kit","kit_sha256","expect_revision")}
