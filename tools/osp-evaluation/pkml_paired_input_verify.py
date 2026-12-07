"""Verify a two-input receipt for an operator-authenticated numerical fixture."""
import json
import re

from adult_profile_verify import DATABASE_PIN, MAX_OUTPUT, require, unique
from adult_projection_verify import BASELINE_PIN, DIGEST, REFERENCE_PIN


def scale(word):
    require(type(word) is str and re.fullmatch(r"(?:0|[1-9][0-9]{0,2}|1000)", word))
    return int(word)


def scales(words):
    require(type(words) in (tuple, list) and len(words) == 2)
    a, b = map(scale, words)
    require(a != b)
    return a, b


def verify_paired(raw, profile, fractions):
    require(0 < len(raw) <= MAX_OUTPUT and raw.endswith(b"\n") and raw.count(b"\n") == 1)
    report = json.loads(raw.decode("ascii"), object_pairs_hook=unique)
    require(type(fractions) is tuple and len(fractions) == 2
            and all(type(n) is int for n in fractions))
    a, b = scales([str(n) for n in fractions])
    expected = {
        "schema": "simumonde-known-pkml-paired-input-run-v1",
        "reference_sha256": REFERENCE_PIN, "database_sha256": DATABASE_PIN,
        "fraction_a_permille": a, "fraction_b_permille": b,
        "parameters_written_a": 96, "parameters_written_b": 96,
        "derived_formula_statuses_retained_each": 53, "explicit_formulas_written": 0,
        "unit_conversions": 0, "fixed_protocol_time": True, "models_run": 3,
        "time_points": 491, "observers": 2, "baseline_trace_sha256": BASELINE_PIN,
        "zero_a": a == 0, "zero_b": b == 0, "disease": False, "treatment_inferred": False,
    }
    hashes = ("source_values_sha256", "trace_a_sha256", "trace_b_sha256")
    require(type(report) is dict and set(report) == set(expected) | set(hashes) |
            {"profile", "comparisons"})
    require(all(type(report[k]) is type(v) and report[k] == v for k, v in expected.items()))
    require(all(type(report[k]) is str and DIGEST.fullmatch(report[k]) for k in hashes))
    require(report["trace_a_sha256"] != report["trace_b_sha256"])
    authored = {"sex": profile.sex_model, "age": profile.age, "height_cm": profile.height_cm,
                "weight_kg": profile.weight_kg, "seed": profile.seed}
    actual = report["profile"]
    require(type(actual) is dict and set(actual) == set(authored) and
            all(type(actual[k]) is type(v) and actual[k] == v for k, v in authored.items()))
    rows = report["comparisons"]
    require(type(rows) is list and len(rows) == 2)
    for row in rows:
        require(type(row) is dict and set(row) == {"a_less", "a_more"})
        require(all(type(n) is int and 0 <= n <= 491 for n in row.values()))
        require(0 < sum(row.values()) <= 491)
        if a == 0:
            require(row["a_more"] == 0)
        if b == 0:
            require(row["a_less"] == 0)
    return report


def wire(report):
    """Emit only verified comparison evidence in the Rust adapter's canonical order."""
    profile = report["profile"]
    directions = "\t".join(str(row[k]) for row in report["comparisons"] for k in ("a_less","a_more"))
    return "\n".join((
        "simumonde-known-pkml-paired-input-native-v1",
        f"identity\t{REFERENCE_PIN}\t{DATABASE_PIN}",
        "profile" + "".join(f"\t{profile[k]}" for k in ("sex","age","height_cm","weight_kg","seed")),
        f"inputs\t{report['fraction_a_permille']}\t{report['fraction_b_permille']}",
        "projection\t96\t96\t53\t0\t0\tfixed-time",
        f"source\t{report['source_values_sha256']}",
        f"baseline\t{BASELINE_PIN}",
        f"trace-a\t{report['trace_a_sha256']}",
        f"trace-b\t{report['trace_b_sha256']}",
        f"compare\t491\t2\t{directions}",
        f"zero\t{str(report['zero_a']).lower()}\t{str(report['zero_b']).lower()}",
        "complete\ttwo-exact-fresh-pairs\tno-disease-no-treatment-inference",
    )) + "\n"
