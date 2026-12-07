"""Verify receipts at the anatomy-to-fixed-numerical-PKML boundary."""
import json
import re

from adult_profile_verify import DATABASE_PIN, MAX_OUTPUT, require, unique

REFERENCE_PIN = "9c2d589dfd85b0f7b07282926d2a594456f0323163c5aee50229778c54378567"
BASELINE_PIN = "1febe33263c7b4948bf136599d205d14d1b7b2c83ed8d484e7889d919ae2dd17"
DIGEST = re.compile(r"[0-9a-f]{64}")


def verify_native(raw, mode, request=None):
    require(mode in ("check", "run") and 0 < len(raw) <= MAX_OUTPUT
            and raw.endswith(b"\n") and raw.count(b"\n") == 1)
    report = json.loads(raw.decode("ascii"), object_pairs_hook=unique)
    require(isinstance(report, dict))
    stock = {"reference_sha256": REFERENCE_PIN, "database_sha256": DATABASE_PIN,
             "unit_conversions": 0, "explicit_formulas_written": 0,
             "disease": False, "treatment_inferred": False}
    if mode == "check":
        expected = {**stock, "schema": "simumonde-known-pkml-adult-projection-preflight-v1",
                    "matched_source_parameters": 96, "ignored_derived_parameters": 53,
                    "parameters_written": 0, "models_run": 0}
        keys = {"source_values_sha256"}
    else:
        expected = {**stock, "schema": "simumonde-known-pkml-adult-projection-run-v1",
                    "parameters_written": 96, "derived_formula_statuses_retained": 53,
                    "models_run": 2, "time_points": 491, "observers": 2,
                    "baseline_trace_sha256": BASELINE_PIN}
        keys = {"source_values_sha256", "projected_trace_sha256", "changed_sample_counts", "profile"}
    require(set(report) == set(expected) | keys)
    require(all(type(report[k]) is type(v) and report[k] == v for k,v in expected.items()))
    for key in keys - {"changed_sample_counts","profile"}:
        require(isinstance(report[key],str) and DIGEST.fullmatch(report[key]))
    if mode == "run":
        require(request is not None)
        applied = {"sex":request.sex_model,"age":request.age,"height_cm":request.height_cm,
                   "weight_kg":request.weight_kg,"seed":request.seed}
        received = report["profile"]
        require(type(received) is dict and set(received)==set(applied) and
                all(type(received[k]) is type(v) and received[k] == v for k,v in applied.items()))
        changes = report["changed_sample_counts"]
        require(type(changes) is list and len(changes) == 2 and
                all(type(n) is int and 0 <= n <= 491 for n in changes))
        require((sum(changes) > 0) == (report["projected_trace_sha256"] != BASELINE_PIN))
    return report

def wire(report):
    profile = report["profile"]
    counts = report["changed_sample_counts"]
    rows = (
        "simumonde-known-pkml-adult-projection-native-v1",
        f"identity\t{REFERENCE_PIN}\t{DATABASE_PIN}",
        "profile" + "".join(f"\t{profile[k]}" for k in ("sex","age","height_cm","weight_kg","seed")),
        f"projection\t{report['parameters_written']}\t{report['derived_formula_statuses_retained']}\t{report['explicit_formulas_written']}\t{report['unit_conversions']}",
        f"source\t{report['source_values_sha256']}",
        f"baseline\t{report['baseline_trace_sha256']}",
        f"projected\t{report['projected_trace_sha256']}",
        f"compared\t{report['time_points']}\t{report['observers']}\t{counts[0]}\t{counts[1]}",
        "complete\ttwo-exact-fresh-comparisons\tno-disease-no-treatment-inference",
    )
    return "\n".join(rows)+"\n"
