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


def omission_envelope(rows):
    """Describe leverage of one animal or one whole experiment, not a CI."""
    checked_rows(rows)
    groups = sorted({row.group for row in rows})
    scopes = {
        "one_animal_removed": [(i,) for i in range(len(rows))],
        "one_experiment_removed": [
            tuple(i for i, row in enumerate(rows) if row.group == group) for group in groups
        ],
    }
    output = []
    for baseline, comparison in combinations(MODELS, 2):
        deltas = paired_deltas(rows, baseline, comparison)
        scores = [mean(values) for values in deltas]
        pair = {"baseline": baseline, "comparison": comparison}
        for name, omissions in scopes.items():
            shifts = []
            for omitted in omissions:
                indices = set(omitted)
                survivors = [value for i, value in enumerate(scores) if i not in indices]
                if survivors:
                    shifts.append(mean(survivors))
            pair[name] = (
                {"cases": len(shifts), "minimum": min(shifts), "maximum": max(shifts),
                 "positive": sum(x > 0 for x in shifts), "negative": sum(x < 0 for x in shifts),
                 "ties": sum(x == 0 for x in shifts)}
                if shifts else {"cases": 0, "status": "no-observed-complement"}
            )
        output.append(pair)
    return {"experiments": len(groups), "pairs": output}
