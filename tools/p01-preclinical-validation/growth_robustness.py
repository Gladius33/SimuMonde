"""Descriptive comparisons on already computed, paired animal errors."""
from itertools import combinations
from math import fsum, isfinite

from audit_ebos import MODELS
from audit_llc import MAX_FUTURE_DAYS


def mean(values):
    return fsum(values) / len(values)


def checked_rows(rows):
    for row in rows:
        days = row.horizons
        if not days or tuple(sorted(set(days))) != days or any(
            type(d) is not int or not 1 <= d <= MAX_FUTURE_DAYS for d in days
        ):
            raise ValueError("invalid observed days")
        if set(row.by_model) != set(MODELS) or any(
            len(values) != len(days) or any(
                type(x) not in (int, float) or not isfinite(x) or x < 0 for x in values
            ) for values in row.by_model.values()
        ):
            raise ValueError("unpaired or invalid error vector")
    return rows


def paired_deltas(rows, baseline, comparison):
    return [tuple(right - left for left, right in zip(row.by_model[baseline],
                  row.by_model[comparison], strict=True)) for row in rows]


def pairwise_agreement(rows):
    """Report weighting sensitivity on the exact same observations."""
    if not rows:
        return {"animals": 0, "observations": 0, "status": "no-observed-pairs"}
    checked_rows(rows)
    pairs = []
    for baseline, comparison in combinations(MODELS, 2):
        deltas = paired_deltas(rows, baseline, comparison)
        animals = [mean(values) for values in deltas]
        packed = [value for values in deltas for value in values]
        pairs.append({
            "baseline": baseline,
            "comparison": comparison,
            "mean_comparison_minus_baseline_per_animal": mean(animals),
            "mean_comparison_minus_baseline_per_observation": mean(packed),
            "animals_lower_error": sum(x < 0 for x in animals),
            "animals_equal_error": sum(x == 0 for x in animals),
            "animals_higher_error": sum(x > 0 for x in animals),
        })
    return {"animals": len(rows), "observations": sum(len(r.horizons) for r in rows),
            "status": "retrospective-paired-errors", "pairs": pairs}
