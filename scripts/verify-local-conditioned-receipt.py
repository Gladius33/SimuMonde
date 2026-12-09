#!/usr/bin/env python3
"""Verify the correspondence between one fictional comparison and its pinned record offline."""
import hashlib
import importlib.util
import json
from pathlib import Path
import re
import sys

sys.dont_write_bytecode = True


def load_sibling(name):
    spec = importlib.util.spec_from_file_location(name, Path(__file__).with_name(name + ".py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


CLIENT = load_sibling("local-experiment-json")
RECEIPT = load_sibling("compare-local-study-receipts")
WRAPPER = {"schema", "action", "document_sha256", "compiled_request_sha256", "receipt"}
LIMIT = 128 * 1024
REVISION = re.compile(r"[a-f0-9]{40}")


def open_record(document, record, *, document_sha, record_sha, kit_sha, revision):
    """Match identities pinned outside both files before evaluating the recorded rows."""
    require = RECEIPT.require
    require(type(document) is bytes and 0 < len(document) <= CLIENT.LIMIT
            and type(record) is bytes and 0 < len(record) <= LIMIT and record.isascii(),
            "expected one bounded authored comparison and one record")
    for value in (document_sha, record_sha, kit_sha):
        require(type(value) is str and RECEIPT.DIGEST.fullmatch(value),
                "expected three externally supplied SHA-256 digests")
    require(type(revision) is str and REVISION.fullmatch(revision), "expected an exact package revision")
    require(hashlib.sha256(document).hexdigest() == document_sha
            and hashlib.sha256(record).hexdigest() == record_sha,
            "document or record differs from its expected digest")
    expected = CLIENT.compile_request(document)
    require(expected.split(b"\n", 4)[3] == CLIENT.COMPARISON_WIRE.encode("ascii"),
            "only the conditioned fictional comparison schema is supported")
    wrapper = json.loads(record, object_pairs_hook=CLIENT.unique, parse_constant=CLIENT.nonstandard_number)
    compiled_sha = hashlib.sha256(expected).hexdigest()
    require(type(wrapper) is dict and set(wrapper) == WRAPPER and RECEIPT.canonical(wrapper) == record
            and wrapper["schema"] == "simumonde-fictional-experiment-json-result-v1"
            and wrapper["action"] == "run" and wrapper["document_sha256"] == document_sha
            and wrapper["compiled_request_sha256"] == compiled_sha and type(wrapper["receipt"]) is dict,
            "noncanonical wrapper or wrapper does not bind the exact authored run")
    inner = RECEIPT.checked(RECEIPT.canonical(wrapper["receipt"]))
    require(inner["revision"] == revision and inner["kit_sha256"] == kit_sha
            and inner["selected_engine"] == "pulse-4.4.0" and inner["request_sha256"] == compiled_sha,
            "receipt does not bind the requested package, provider and input")
    return inner


def verify(document, record, **pins):
    inner = open_record(document, record, **pins)
    CLIENT.check_comparison_output(document, inner, True)
    route, header, *pairs = inner["rendered_output"].splitlines()
    require = RECEIPT.require
    require(route.split("\t")[2] == "fictional-provider-owned-physiology-only",
            "comparison declared an unexpected scope")
    frontier = int(header.split("\t")[4])
    return {"schema": "simumonde-offline-conditioned-record-verification-v1",
            "record_sha256": pins["record_sha"], "document_sha256": pins["document_sha"],
            "kit_sha256": inner["kit_sha256"], "revision": inner["revision"],
            "program_sha256": inner["program_sha256"], "request_sha256": inner["request_sha256"],
            "output_sha256": inner["output_sha256"], "engine": inner["selected_engine"],
            "frontier_ms": frontier, "sample_count": len(pairs),
            "common_prefix_count": sum(int(row.split("\t")[1]) <= frontier for row in pairs),
            "native_executed_by_verifier": False, "authenticity_established": False,
            "independent_execution_established": False, "clinical_validation": False}
