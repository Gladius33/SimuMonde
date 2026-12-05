#!/usr/bin/env python3
"""Capture or recompute an offline fictional SimuMonde study."""
import argparse
import base64
import binascii
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from receipt_traces import VALIDATORS
from study_inputs import (
    CARDIO_PRESET_RESULT, CARDIO_RESULT, FACTORIAL_RESULT, RECEIPT_LIMIT, REQUEST_LIMIT, SHA_RE, digest, native_identity, read_regular, request_body,
    require, snapshot_data, snapshot_native, study_result_schema, unique_object,
)

SCHEMA = "simumonde-p01-local-study-v1"
INTENT = "fictional-training-only"
RESULT_HEADER = b"simumonde-api-airway-support-set-v1\tpulse-4.4.0\t5e29e5b\t"
MAX_RESULT = 16384
RESULT_TIMEOUT = 500
IDENTITIES = {"rust_api_sha256", "pulse_probe_sha256", "technical_manifest_sha256"}


def canonical(value):
    return (json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=True) + "\n").encode()


def b64(raw):
    return base64.b64encode(raw).decode("ascii")


def result_body(raw, request=None):
    header = RESULT_HEADER if request is None else (
        study_result_schema(request) + b"\tpulse-4.4.0\t5e29e5b\t"
    )
    lines = raw.split(b"\n")
    fictional = any(header.startswith(schema+b"\t") for schema in (FACTORIAL_RESULT, CARDIO_RESULT, CARDIO_PRESET_RESULT))
    declared_scope=b"\tfictional-model-only" if fictional else b"\tclinical-use-unsupported"
    limit=2*MAX_RESULT if fictional else MAX_RESULT
    require(0 < len(raw) <= limit and raw.isascii() and len(lines) >= 5
            and lines[0].startswith(header) and lines[0].endswith(declared_scope)
            and lines[-1] == b"", "invalid training study result")
    validator = VALIDATORS.get(header.split(b"\t", 1)[0])
    if validator is not None:
        validator(lines[:-1], request)
    return raw


def receipt(request, result, identity):
    return {
        "schema": SCHEMA, "scope": INTENT, "identity": identity,
        "request_base64": b64(request), "request_sha256": digest(request),
        "result_base64": b64(result), "result_sha256": digest(result),
    }


def read_receipt(path):
    raw = read_regular(path, RECEIPT_LIMIT)
    result = json.loads(raw, object_pairs_hook=unique_object)
    fields = {"schema", "scope", "identity", "request_base64", "request_sha256",
              "result_base64", "result_sha256"}
    require(isinstance(result, dict) and set(result) == fields and canonical(result) == raw
            and result["schema"] == SCHEMA and result["scope"] == INTENT, "invalid study receipt")
    identity = result["identity"]
    require(isinstance(identity, dict) and set(identity) == IDENTITIES
            and all(isinstance(v, str) and SHA_RE.fullmatch(v) for v in identity.values()),
            "invalid study identities")
    blobs = []
    for key in ("request", "result"):
        encoded = result[key + "_base64"]
        require(isinstance(encoded, str), "invalid study data encoding")
        raw_blob = base64.b64decode(encoded, validate=True)
        body = request_body(raw_blob) if key == "request" else result_body(raw_blob, blobs[0])
        require(b64(body) == encoded and digest(body) == result[key + "_sha256"],
                "study resource digest mismatch")
        blobs.append(body)
    return result, *blobs


def capture_file(dest, body):
    # Publish only a complete file and never replace an existing path.
    tmp = None
    try:
        with tempfile.NamedTemporaryFile(dir=dest.parent, delete=False) as file:
            tmp = Path(file.name)
            file.write(body)
            file.flush()
            os.fsync(file.fileno())
        os.link(tmp, dest)
    finally:
        if tmp is not None:
            tmp.unlink(missing_ok=True)


def run_study(rust, pulse, data, expected, request):
    schema=study_result_schema(request)
    rust, pulse, data = (Path(os.path.abspath(p)) for p in (rust, pulse, data))
    native = {k: v for k, v in expected.items() if k != "technical_manifest_sha256"}
    with tempfile.TemporaryDirectory(prefix="simumonde-study-") as directory:
        work = Path(directory)
        copied_api, copied_pulse = snapshot_native(rust, pulse, work / "runtime", native)
        snapshot = work / "data"
        manifest, _ = snapshot_data(data, snapshot)
        require(manifest == expected["technical_manifest_sha256"], "data snapshot does not match trusted identity")
        mode=(["fictional-factorial-run-stdin"] if schema==FACTORIAL_RESULT
              else ["request-stdin","run","pulse-4.4.0"])
        info = subprocess.run(
            [str(copied_api), *mode, str(copied_pulse), str(snapshot)],
            cwd=work, input=request, capture_output=True, timeout=RESULT_TIMEOUT,
            env={"PATH": os.defpath, "LC_ALL": "C", "HOME": str(work), "TMPDIR": str(work)},
        )
        require(info.returncode == 0 and not info.stderr, "native study did not complete")
        require(native_identity(copied_api, copied_pulse) == native, "study images changed during execution")
        return result_body(info.stdout, request)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("capture", "replay", "verify"))
    parser.add_argument("receipt", type=Path)
    parser.add_argument("--request", type=Path)
    parser.add_argument("--rust", type=Path)
    parser.add_argument("--pulse", type=Path)
    parser.add_argument("--data", type=Path)
    parser.add_argument("--rust-sha")
    parser.add_argument("--pulse-sha")
    parser.add_argument("--manifest-sha")
    args = parser.parse_args()
    try:
        if args.action == "verify":
            require(all(value is None for value in (args.request, args.rust, args.pulse, args.data,
                                                    args.rust_sha, args.pulse_sha, args.manifest_sha)),
                    "verify does not run configured executables")
            meta, _, _ = read_receipt(args.receipt)
            print(canonical({"status": "receipt-integrity-only", "result_sha256": meta["result_sha256"],
                             "scope": INTENT}).decode().strip())
            return 0
        expected = {"rust_api_sha256": args.rust_sha, "pulse_probe_sha256": args.pulse_sha,
                    "technical_manifest_sha256": args.manifest_sha}
        require(all(p is not None for p in (args.rust, args.pulse, args.data))
                and all(v is not None and SHA_RE.fullmatch(v) for v in expected.values()),
                "capture/replay requires binaries and explicit trusted SHA-256 identities")
        if args.action == "capture":
            require(args.request is not None, "capture requires a fictional request file")
            require(not os.path.lexists(args.receipt), "receipt already exists")
            request = request_body(read_regular(args.request, REQUEST_LIMIT))
            result = run_study(args.rust, args.pulse, args.data, expected, request)
            capture_file(args.receipt, canonical(receipt(request, result, expected)))
            status = "captured"
        else:
            require(args.request is None, "replay uses the exact original request")
            meta, request, prior = read_receipt(args.receipt)
            require(expected == meta["identity"], "supplied identities differ from the receipt")
            result = run_study(args.rust, args.pulse, args.data, expected, request)
            require(result == prior, "native study did not replay byte-for-byte")
            status = ("exact-replay" if study_result_schema(request) ==
                      b"simumonde-api-airway-support-set-v1" else "exact-recomputation")
        print(canonical({"status": status, "result_sha256": digest(result), "scope": INTENT}).decode().strip())
        return 0
    except (OSError, ValueError, binascii.Error, subprocess.TimeoutExpired) as error:
        print(f"study refused: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
