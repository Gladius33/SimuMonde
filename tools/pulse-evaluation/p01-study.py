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
import time

from receipt_traces import (
    VALIDATORS, preset_timing_difference, validate_timeline_extension_requests,
    verified_study_long_rows, verify_timeline_extension,
)
from study_inputs import (
    BATCH_RECEIPT_LIMIT, BATCH_REQUEST_LIMIT, CARDIO_PRESET_RESULT, CARDIO_RESULT, COPD_WINDOW_RESULT, FACTORIAL_RESULT, SHUNT_FACTORIAL_RESULT,
    RECEIPT_LIMIT, REQUEST_LIMIT, SHA_RE, batch_request, bound_preset_timing, compose_batch, digest, native_identity, read_regular, request_body,
    collect_worker, require, snapshot_data, snapshot_native, study_result_schema, unique_object,
)

SCHEMA = "simumonde-p01-local-study-v1"
INTENT = "fictional-training-only"
RESULT_HEADER = b"simumonde-api-airway-support-set-v1\tpulse-4.4.0\t5e29e5b\t"
MAX_RESULT = 16384
RESULT_TIMEOUT = 500
BATCH_TIMEOUT = 700
BATCH_RECEIPT = "simumonde-p01-local-study-batch-receipt-v1"
EXPORT_LIMIT = 1024 * 1024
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
    fictional = any(header.startswith(schema+b"\t") for schema in (FACTORIAL_RESULT, SHUNT_FACTORIAL_RESULT, CARDIO_RESULT, CARDIO_PRESET_RESULT))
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


def decode_receipt(raw):
    require(0 < len(raw) <= RECEIPT_LIMIT, "invalid individual receipt size")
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


def read_receipt(path):
    return decode_receipt(read_regular(path, RECEIPT_LIMIT))


def batch_receipt(spec, results, identity):
    cases = batch_request(spec)
    require(len(cases) == len(results), "incomplete batch result")
    return {"schema": BATCH_RECEIPT, "scope": INTENT,
            "batch_base64": b64(spec), "batch_sha256": digest(spec),
            "cases": [{"id": name, "study": receipt(req, result_body(res, req), identity)}
                      for (name, req), res in zip(cases, results, strict=True)]}


def read_batch_receipt(path):
    raw = read_regular(path, BATCH_RECEIPT_LIMIT)
    try:
        bundle = json.loads(raw, object_pairs_hook=unique_object)
        require(isinstance(bundle,dict) and set(bundle) ==
                {"schema","scope","batch_base64","batch_sha256","cases"}
                and bundle["schema"] == BATCH_RECEIPT and bundle["scope"] == INTENT
                and canonical(bundle) == raw, "invalid receipt bundle")
    except RecursionError as error:
        raise ValueError("receipt bundle is too deeply nested") from error
    require(isinstance(bundle["batch_base64"], str), "invalid batch encoding")
    spec = base64.b64decode(bundle["batch_base64"], validate=True)
    require(b64(spec) == bundle["batch_base64"] and digest(spec) == bundle["batch_sha256"],
            "batch input digest mismatch")
    cases = batch_request(spec)
    objects = bundle["cases"]
    require(isinstance(objects,list) and len(objects) == len(cases), "batch cases differ")
    identity, checked = None, []
    for (name, raw_req), obj in zip(cases,objects,strict=True):
        require(isinstance(obj,dict) and set(obj) == {"id","study"} and obj["id"] == name,
                "case identity/order mismatch")
        rec, request, result = decode_receipt(canonical(obj["study"]))
        if identity is None:
            identity = rec["identity"]
        require(rec["identity"] == identity and request == raw_req, "case request or provider identity differs")
        checked.append((name, request, result))
    return spec, identity, checked


def export_batch(spec, checked, case_names=None, fields=None):
    """Preserve authored ordering and validate projection against every selected case."""
    cases = batch_request(spec)
    require([(name,req) for name,req,_ in checked] == cases,"export input identity or order differs")
    case_names = case_names or [name for name,_ in cases]
    require(all(isinstance(n,str) and n.isascii() for n in case_names)
            and len(set(case_names))==len(case_names)
            and set(case_names)<={name for name,_ in cases}, "unknown or duplicate export case")
    if fields is not None:
        require(all(isinstance(n,str) and n.isascii() for n in fields)
                and len(set(fields))==len(fields) and 1<=len(fields)<=9, "invalid export signal selection")
        fields = [n.encode("ascii") for n in fields]
    out = [b"simumonde-fictional-study-batch-export-v1\tfictional-training-only",
           b"batch-sha256\t" + digest(spec).encode(),
           b"columns\tcase-id\tmodel-schema\telapsed-ms\tsignal\tunit\tchannel\tvalue\tvalue-type\tmodel-scope"]
    rows = []
    for name, req, data in checked:
        if name in case_names:
            rows.extend(verified_study_long_rows(name.encode(),req,data,fields))
    require(bool(rows), "no verified rows to export")
    out.extend(rows)
    out.append(f"complete\t{len(rows)}\tno-patient-treatment-or-outcomes-inferred".encode())
    raw = b"\n".join(out)+b"\n"
    require(0 < len(raw) <= EXPORT_LIMIT, "export exceeds byte bound")
    return raw, len(rows)


def contrast_batch(spec, checked, first, second):
    cases = batch_request(spec)
    require([(name,req) for name,req,_ in checked] == cases,"contrast input identity or order differs")
    lookup = {name:(req,data) for name,req,data in checked}
    require(first in lookup and second in lookup and first != second,"two distinct known cases required")
    req_a,raw_a = lookup[first]
    req_b,raw_b = lookup[second]
    earliest,later = bound_preset_timing(req_a,req_b)
    rows = preset_timing_difference(raw_a,raw_b,req_a,req_b,earliest)
    require(bool(rows),"no verified comparison")
    out = [b"simumonde-fictional-preset-timing-contrast-v1\twithin-model-only",
           b"batch-sha256\t" + digest(spec).encode(),
           f"paired-cases\t{first}\t{second}\t{earliest}\t{later}".encode(),
           b"columns\telapsed-ms\tsignal\tunit\tchannel\tearlier-value\tlater-value\tlater-minus-earlier\tmodel-scope",
           *rows, f"complete\t{len(rows)}\tno-patient-treatment-or-outcomes-inferred".encode()]
    raw = b"\n".join(out)+b"\n"
    require(0 < len(raw) <= EXPORT_LIMIT, "contrast exceeds byte bound")
    return raw, len(rows)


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


def parallel_window_supported():
    # The opt-in mode relies on POSIX process-group cleanup and has native
    # reproduction evidence only on Linux.
    return sys.platform.startswith("linux")


def run_studies(rust, pulse, data, expected, requests, deadline_sec=RESULT_TIMEOUT, *, parallel_window=False):
    require(1 <= len(requests) <= 4, "invalid number of local studies")
    require(type(parallel_window) is bool, "invalid native study scheduling option")
    schemas = [study_result_schema(request) for request in requests]
    require(not parallel_window or schemas == [COPD_WINDOW_RESULT],
            "parallel scheduling is only available for one fictional support window")
    require(not parallel_window or parallel_window_supported(),
            "parallel native support windows are only enabled on Linux")
    rust, pulse, data = (Path(os.path.abspath(p)) for p in (rust, pulse, data))
    native = {k: v for k, v in expected.items() if k != "technical_manifest_sha256"}
    deadline = time.monotonic() + deadline_sec
    with tempfile.TemporaryDirectory(prefix="simumonde-study-") as directory:
        work = Path(directory)
        copied_api, copied_pulse = snapshot_native(rust, pulse, work / "runtime", native)
        snapshot = work / "data"
        manifest, _ = snapshot_data(data, snapshot)
        require(manifest == expected["technical_manifest_sha256"], "data snapshot does not match trusted identity")
        roots = [snapshot]
        if parallel_window:
            for i in (1, 2):
                branch = work / f"data-{i}"
                completed, _ = snapshot_data(snapshot, branch)
                require(completed == manifest, "private technical copies disagree")
                roots.append(branch)

        def recheck_inputs():
            require(native_identity(copied_api, copied_pulse) == native, "study images changed during execution")
            for root in roots:
                observed_assets, _ = snapshot_data(root)
                require(observed_assets == manifest, "technical asset manifest changed during execution")

        results = []
        for schema, request in zip(schemas,requests,strict=True):
            remaining = deadline - time.monotonic()
            require(remaining > 0, "native study deadline expired")
            direct_factorial = (schema in (FACTORIAL_RESULT, SHUNT_FACTORIAL_RESULT)
                                and not request.startswith(b"simumonde-fictional-experiment-v1\n"))
            mode=(["fictional-factorial-run-stdin"] if direct_factorial
                  else ["request-stdin","run","pulse-4.4.0"])
            limit = 2*MAX_RESULT if schema in (FACTORIAL_RESULT,SHUNT_FACTORIAL_RESULT,CARDIO_RESULT,CARDIO_PRESET_RESULT) else MAX_RESULT
            if parallel_window:
                mode = ["request-window-parallel-stdin"]
            try:
                response = collect_worker(
                    [str(copied_api), *mode, str(copied_pulse), *map(str, roots)],
                    cwd=work, input=request, timeout=min(RESULT_TIMEOUT, remaining), output_limit=limit,
                    **({"window_error_frame": True} if schema == COPD_WINDOW_RESULT else {}),
                    env={"PATH": os.defpath, "LC_ALL": "C", "HOME": str(work), "TMPDIR": str(work)},
                )
            except Exception:
                if parallel_window:
                    recheck_inputs()
                raise
            recheck_inputs()
            results.append(result_body(response, request))
        return results


def run_study(rust, pulse, data, expected, request, *, parallel_window=False):
    return run_studies(rust, pulse, data, expected, [request], parallel_window=parallel_window)[0]


def compare_timeline_receipts(short_raw, short_pin, long_raw, long_pin):
    """Offline comparison; caller-supplied pins bind bytes, not provenance."""
    require(isinstance(short_pin, str) and isinstance(long_pin, str)
            and SHA_RE.fullmatch(short_pin) and SHA_RE.fullmatch(long_pin),
            "both receipts require exact expected SHA-256 digests")
    require(digest(short_raw) == short_pin and digest(long_raw) == long_pin,
            "receipt does not match the operator-supplied digest")
    short, short_request, short_result = decode_receipt(short_raw)
    long, long_request, long_result = decode_receipt(long_raw)
    require(short["identity"] == long["identity"], "different native execution identity")
    found = verify_timeline_extension(short_request, short_result, long_request, long_result)
    return {
        "schema": "simumonde-p01-authored-prefix-extension-v1",
        "scope": INTENT,
        "short_receipt_sha256": short_pin,
        "extended_receipt_sha256": long_pin,
        **found,
        "solver_executed": False,
        "native_state_restored": False,
        "independent_execution_established": False,
        "authenticity_established": False,
        "clinical_validation": False,
    }


def recompute_timeline_extension(short_raw, short_pin, long_request, expected, rust, pulse, data):
    """Recompute a longer fictional trajectory, not a restored native checkpoint."""
    require(isinstance(short_pin, str) and SHA_RE.fullmatch(short_pin)
            and digest(short_raw) == short_pin, "prefix receipt does not match the operator-supplied digest")
    short, short_request, short_result = decode_receipt(short_raw)
    require(expected == short["identity"], "different native execution identity")
    long_request = request_body(long_request)
    validate_timeline_extension_requests(short_request, long_request)
    new_result = run_study(rust, pulse, data, expected, long_request)
    fields = verify_timeline_extension(short_request, short_result, long_request, new_result)
    record = canonical(receipt(long_request, new_result, expected))
    return record, {
        "schema": "simumonde-p01-recomputed-timeline-extension-v1", "scope": INTENT,
        "short_receipt_sha256": short_pin, "extended_receipt_sha256": digest(record),
        **fields,
        "solver_executed": True, "recomputed_from_start": True, "native_state_restored": False,
        "authenticity_established": False, "clinical_validation": False,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("capture", "replay", "verify", "batch-plan", "batch-verify", "batch-export", "batch-contrast", "timeline-extension", "timeline-extend"))
    parser.add_argument("receipt", type=Path)
    parser.add_argument("--request", type=Path)
    parser.add_argument("--case", action="append", nargs=2, metavar=("ID","REQUEST"))
    parser.add_argument("--include-case", action="append")
    parser.add_argument("--signal", action="append")
    parser.add_argument("--output", type=Path)
    parser.add_argument("--earlier-case")
    parser.add_argument("--later-case")
    parser.add_argument("--extended-receipt", type=Path)
    parser.add_argument("--receipt-sha")
    parser.add_argument("--extended-receipt-sha")

    parser.add_argument("--rust", type=Path)
    parser.add_argument("--pulse", type=Path)
    parser.add_argument("--data", type=Path)
    parser.add_argument("--rust-sha")
    parser.add_argument("--pulse-sha")
    parser.add_argument("--manifest-sha")
    args = parser.parse_args()
    try:
        timeline_args = (args.extended_receipt, args.receipt_sha, args.extended_receipt_sha)
        if args.action == "timeline-extension":
            require(all(value is not None for value in timeline_args),
                    "provide the extended receipt and both expected digests")
            require(all(value is None for value in (args.request, args.rust, args.pulse, args.data,
                                                    args.rust_sha, args.pulse_sha, args.manifest_sha, args.case,
                                                    args.include_case, args.signal, args.output, args.earlier_case,
                                                    args.later_case)), "extension checking needs only two receipts")
            result = compare_timeline_receipts(
                read_regular(args.receipt, RECEIPT_LIMIT), args.receipt_sha,
                read_regular(args.extended_receipt, RECEIPT_LIMIT), args.extended_receipt_sha,
            )
            print(canonical(result).decode().strip())
            return 0
        if args.action == "timeline-extend":
            require(args.receipt_sha is not None and args.request is not None and args.output is not None
                    and not os.path.lexists(args.output), "provide pinned prefix, longer request and a new output path")
            require(all(value is None for value in (args.extended_receipt, args.extended_receipt_sha, args.case,
                                                    args.include_case, args.signal, args.earlier_case, args.later_case)),
                    "recomputation accepts one explicitly extended timeline")
            expected = {"rust_api_sha256": args.rust_sha, "pulse_probe_sha256": args.pulse_sha,
                        "technical_manifest_sha256": args.manifest_sha}
            require(all(p is not None for p in (args.rust, args.pulse, args.data))
                    and all(v is not None and SHA_RE.fullmatch(v) for v in expected.values()),
                    "recomputation requires the original explicitly trusted build and data digests")
            raw, report = recompute_timeline_extension(
                read_regular(args.receipt, RECEIPT_LIMIT), args.receipt_sha,
                read_regular(args.request, REQUEST_LIMIT), expected, args.rust, args.pulse, args.data,
            )
            capture_file(args.output, raw)
            print(canonical(report).decode().strip())
            return 0
        require(all(value is None for value in timeline_args), "extension options require timeline-extension or timeline-extend")
        if args.action == "batch-contrast":
            require(args.earlier_case is not None and args.later_case is not None,
                    "an earlier and a later preset case are required")
            require(args.output is not None and not os.path.lexists(args.output), "new contrast path required")
            require(all(value is None for value in (args.request, args.rust, args.pulse, args.data,
                                                    args.rust_sha, args.pulse_sha, args.manifest_sha, args.case,
                                                    args.include_case,args.signal)),
                    "timing contrast uses only a verified local receipt and two cases")
            spec, _, items = read_batch_receipt(args.receipt)
            shaped, rows = contrast_batch(spec,items,args.earlier_case,args.later_case)
            capture_file(args.output,shaped)
            print(canonical({"status":"verified-batch-contrast","rows":rows,
                             "batch_sha256":digest(spec),"contrast_sha256":digest(shaped),
                             "solver_executed":False,"scope":INTENT}).decode().strip())
            return 0
        require(args.earlier_case is None and args.later_case is None,"pair selectors require batch-contrast")
        if args.action == "batch-export":
            require(args.output is not None and not os.path.lexists(args.output), "new export path required")
            require(all(value is None for value in (args.request, args.rust, args.pulse, args.data,
                                                    args.rust_sha, args.pulse_sha, args.manifest_sha, args.case)),
                    "an export uses only a verified local receipt")
            spec, _, items = read_batch_receipt(args.receipt)
            shaped, rows = export_batch(spec, items, args.include_case, args.signal)
            capture_file(args.output,shaped)
            print(canonical({"status":"verified-batch-export","rows":rows,
                             "batch_sha256":digest(spec),"export_sha256":digest(shaped),
                             "solver_executed":False,"scope":INTENT}).decode().strip())
            return 0
        require(all(value is None for value in (args.include_case,args.signal,args.output)),
                "export selectors require batch-export")
        if args.action == "batch-plan":
            require(args.case is not None and 2 <= len(args.case) <= 4, "two to four --case ID REQUEST entries are required")
            require(all(value is None for value in (args.request, args.rust, args.pulse, args.data,
                                                    args.rust_sha, args.pulse_sha, args.manifest_sha)),
                    "planning does not accept or run configured executables")
            spec = compose_batch([(name,read_regular(Path(source),REQUEST_LIMIT)) for name,source in args.case])
            capture_file(args.receipt,spec)
            print(canonical({"status":"authored-batch-planned","batch_sha256":digest(spec),
                             "case_count":len(args.case),"scope":INTENT}).decode().strip())
            return 0
        require(args.case is None,"case paths are accepted only in batch-plan")
        if args.action in ("verify", "batch-verify"):
            require(all(value is None for value in (args.request, args.rust, args.pulse, args.data,
                                                    args.rust_sha, args.pulse_sha, args.manifest_sha)),
                    "verify does not run configured executables")
            if args.action == "batch-verify":
                spec, _, items = read_batch_receipt(args.receipt)
                print(canonical({"status":"batch-receipt-integrity-only","batch_sha256":digest(spec),
                                 "cases":{name:digest(result) for name,_,result in items},
                                 "scope":INTENT}).decode().strip())
                return 0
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
    except (OSError, ValueError, binascii.Error, RecursionError, subprocess.TimeoutExpired) as error:
        print(f"study refused: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
