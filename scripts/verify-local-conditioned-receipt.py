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


def read_local(path, maximum):
    from stat import S_ISREG

    info = path.lstat()
    RECEIPT.require(S_ISREG(info.st_mode) and 0 < info.st_size <= maximum,
                    "expected one bounded regular local file")
    with path.open("rb") as stream:
        return stream.read(maximum + 1)


def main():
    import argparse

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("document", type=Path)
    parser.add_argument("record", type=Path)
    for pin in ("document-sha256", "record-sha256", "kit-sha256", "revision"):
        parser.add_argument("--" + pin, required=True)
    args = parser.parse_args()
    try:
        result = verify(read_local(args.document, CLIENT.LIMIT), read_local(args.record, LIMIT),
                        document_sha=args.document_sha256, record_sha=args.record_sha256,
                        kit_sha=args.kit_sha256, revision=args.revision)
    except (OSError, ValueError, TypeError, KeyError, RecursionError) as error:
        parser.exit(2, f"local conditioned comparison refused: {error}\n")
    sys.stdout.buffer.write(RECEIPT.canonical(result))


if __name__ == "__main__":
    main()
