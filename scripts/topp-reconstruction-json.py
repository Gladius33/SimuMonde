#!/usr/bin/env python3
"""Bind a local fictional metabolic reconstruction record to exact prior evidence."""
import hashlib
import importlib.util
import json
from pathlib import Path
import re

LIMIT = 64 * 1024
CHECKPOINT = "simumonde-topp-reconstruction-json-v1"
CLOCK = "topp-source-model-day"
SCOPE = "fictional-metabolic-subsystem-only"
MODEL_SHA = "e86507d1dc05cbc37d5145eaaafb0ac627ba6f71d69652b3c72a9d129e15851a"
WHEEL_SHA = "bc8736c90bdfaa98d52311bdda6a133aaaa919085473e0b6d4ae59984dd236be"
RECEIPT = "simumonde-topp-reference-json-receipt-v1"
HEX = re.compile(r"[0-9a-f]{64}")
REV = re.compile(r"[0-9a-f]{40}")


def need(ok, message):
    if not ok:
        raise ValueError(message)


def sha(body):
    return hashlib.sha256(body).hexdigest()


def canonical(body):
    return (json.dumps(body, separators=(",", ":"), sort_keys=True, ensure_ascii=True, allow_nan=False)
            + "\n").encode("ascii")


def load_fixed(name, file):
    path = Path(__file__).with_name(file)
    spec = importlib.util.spec_from_file_location(name, path)
    code = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(code)
    return code


def parse_canonical(raw, expected):
    need(type(raw) is bytes and 0 < len(raw) <= LIMIT, "invalid reconstruction document size")
    need(type(expected) is str and HEX.fullmatch(expected) and sha(raw) == expected,
         "reconstruction document does not match the caller's trusted digest")
    value = json.loads(raw.decode("ascii"))
    need(type(value) is dict and canonical(value) == raw, "expected canonical result bytes")
    return value


def request_parts(request, day):
    lines = request.decode("ascii").splitlines()
    need(len(lines) >= 8 and type(day) is int and 0 < day <= 365,
         "expected a noninitial source-day checkpoint")
    grid = [int(x.split("\t")[1]) for x in lines[5:]]
    cut = int(lines[4].split("\t")[1])
    need(day in grid[1:-1], "reconstruction day must be a noninitial, nonfinal sample")
    return cut, ("parameter-change-not-applied" if day <= cut else "parameter-change-applied")


def verify_receipt(raw, expected, document, request, operator):
    receipt = parse_canonical(raw, expected)
    same = {"schema": RECEIPT, "scope": SCOPE, "clock": CLOCK, "action": "run",
            **operator, "document_sha256": sha(document), "compiled_request_sha256": sha(request)}
    need(all(receipt.get(k) == v for k, v in same.items()), "prior result belongs to another request or kit")
    need(receipt.get("native_executed") is True and all(receipt.get(k) is False for k in (
        "includes_vendor_assets", "state_coupling", "clinical_validation", "delivery_authorized")),
        "not a bounded fictional native result")
    provider = receipt.get("provider_identity")
    need(type(provider) is dict and provider.get("model_sha256") == MODEL_SHA
         and provider.get("wheel_sha256") == WHEEL_SHA and type(provider.get("worker_sha256")) is str
         and HEX.fullmatch(provider["worker_sha256"]), "prior result lacks exact provider identity")
    trace = receipt.get("rendered_output")
    need(type(trace) is str and trace.isascii() and 0 < len(trace) <= 16 * 1024
         and receipt.get("output_sha256") == sha(trace.encode("ascii")),
         "prior result trace does not match its own digest")
    return trace.encode("ascii"), provider


def verify_checkpoint(raw, expected, document, request, operator):
    c = parse_canonical(raw, expected)
    signature = {"schema": CHECKPOINT, "scope": SCOPE, "clock": CLOCK, **operator,
                 "document_sha256": sha(document), "compiled_request_sha256": sha(request)}
    need(all(c.get(k) == v for k, v in signature.items()), "checkpoint belongs to another request or kit")
    day = c.get("source_model_day")
    _, phase = request_parts(request, day)
    need(c.get("boundary_phase") == phase and c.get("native_state_archive") is False
         and c.get("clinical_validation") is False, "invalid checkpoint phase or scope")
    for field in ("reference_receipt_sha256", "worker_sha256"):
        need(type(c.get(field)) is str and HEX.fullmatch(c[field]), "incomplete checkpoint identity")
    need(c.get("model_sha256") == MODEL_SHA and c.get("wheel_sha256") == WHEEL_SHA,
         "unsupported checkpoint provider")
    inner = c.get("checkpoint_tsv")
    need(type(inner) is str and inner.isascii() and 0 < len(inner) <= 17 * 1024
         and c.get("checkpoint_tsv_sha256") == sha(inner.encode("ascii")), "invalid inner checkpoint")
    fields, _, payload = inner.partition("\n")
    header = fields.split("\t")
    need(len(header) == 7 and header[:5] == ["simumonde-topp-observed-checkpoint-v1", CLOCK,
          MODEL_SHA, str(day), phase] and header[5] == str(len(request))
          and payload.encode("ascii").startswith(request)
          and header[6] == str(len(payload) - len(request)), "inner checkpoint differs from its envelope")
    return c, inner.encode("ascii")
