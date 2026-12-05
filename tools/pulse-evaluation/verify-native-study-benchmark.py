#!/usr/bin/env python3
"""Check that two trusted native benchmark reports share their input identity."""
import argparse
import hashlib
import json
from pathlib import Path
import runpy

from study_inputs import SHA_RE, unique_object, read_regular, require

BENCH = runpy.run_path(str(Path(__file__).with_name("benchmark-native-studies.py")))


def read_report(path, expected_receipt):
    raw = read_regular(path, 32768)
    report = json.loads(raw, object_pairs_hook=unique_object)
    need = {"schema","scope","limits","host","reading_snapshot_is_outside_wall_interval",
            "receipt_sha256","identity","request_sha256","result_sha256","samples","summary",
            "clinical_validation","checkpoint_equivalence_claimed"}
    require(isinstance(report,dict) and set(report) == need and report["schema"] == BENCH["OUTPUT"]
            and report["scope"] == BENCH["SCOPE"] and report["limits"] == BENCH["LIMITS"]
            and report["receipt_sha256"] == expected_receipt
            and report["reading_snapshot_is_outside_wall_interval"] is True
            and report["clinical_validation"] is False and report["checkpoint_equivalence_claimed"] is False,
            "benchmark scope or expected receipt identity does not match")
    ids = report["identity"]
    require(isinstance(ids,dict) and set(ids) == {"rust_api_sha256","pulse_probe_sha256","technical_manifest_sha256"}
            and all(isinstance(value,str) and SHA_RE.fullmatch(value)
                    for value in [report["request_sha256"], report["result_sha256"], *ids.values()]),
            "malformed benchmark provenance")
    host = report["host"]
    require(isinstance(host,dict) and set(host) == {"release","machine","available_logical_cpus"}
            and all(isinstance(host[key],str) and 0 < len(host[key]) <= 100 for key in ("release","machine"))
            and type(host["available_logical_cpus"]) is int and host["available_logical_cpus"] > 0,
            "malformed benchmark host")
    require(isinstance(report["samples"],list)
            and all(isinstance(item,dict) for item in report["samples"])
            and BENCH["summarize"](report["samples"],report["result_sha256"]) == report["summary"],
            "benchmark summary disagrees with measured samples")
    return report, hashlib.sha256(raw).hexdigest()


def pair(first, second, first_receipt, second_receipt):
    require(all(isinstance(value,str) and SHA_RE.fullmatch(value) for value in (first_receipt,second_receipt))
            and first_receipt != second_receipt, "two distinct known trusted receipts required")
    a, sha_a = read_report(first, first_receipt)
    b, sha_b = read_report(second, second_receipt)
    require(a["identity"] == b["identity"] and a["host"] == b["host"]
            and a["request_sha256"] != b["request_sha256"] and a["result_sha256"] != b["result_sha256"]
            and len(a["samples"]) == len(b["samples"]), "benchmark reports do not measure comparable independent jobs")
    return {"scope": "two-fictional-native-jobs-on-one-observed-host",
            "report_sha256": [sha_a, sha_b], "exact_recomputed_results_checked": True,
            "faster_is_not_fidelity_or_throughput_proof": True, "clinical_validation": False}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("first", type=Path)
    parser.add_argument("second", type=Path)
    parser.add_argument("--first-receipt-sha", required=True)
    parser.add_argument("--second-receipt-sha", required=True)
    args = parser.parse_args()
    try:
        result = pair(args.first,args.second,args.first_receipt_sha,args.second_receipt_sha)
    except (OSError,ValueError) as error:
        parser.exit(2, f"benchmark reports refused: {error}\n")
    print(json.dumps(result,sort_keys=True))


if __name__ == "__main__":
    main()
