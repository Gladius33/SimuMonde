"""Retrospective matched followup, never a deployment or coverage rule."""

from itertools import combinations
from math import fsum

from audit_ebos import MODELS
from audit_llc import MAX_FUTURE_DAYS


def mean(values):
    return fsum(values) / len(values)


def matched_horizons(rows):
    """Compare the same animals on two distinct actually measured days."""
    if any(not row.horizons for row in rows):
        raise ValueError("empty subject observations")
    packed = [
        {day: tuple(row.by_model[model][i] for model in MODELS)
         for i, day in enumerate(row.horizons)}
        for row in rows
    ]
    report = []
    for near, far in combinations(range(1, MAX_FUTURE_DAYS + 1), 2):
        pairs = [(r[near], r[far]) for r in packed if near in r and far in r]
        near_observed = [r[near] for r in packed if near in r]
        far_observed = [r[far] for r in packed if far in r]
        base = {"near_day": near, "far_day": far, "animals_with_both_days": len(pairs),
                "animals_with_near_day": len(near_observed), "animals_with_far_day": len(far_observed)}
        if not pairs:
            report.append(base | {"status": "no-observed-pairs"})
            continue
        model_report = {}
        for i, model in enumerate(MODELS):
            before = [a[i] for a, _ in pairs]
            after = [b[i] for _, b in pairs]
            drift = [b - a for a, b in zip(before, after, strict=True)]
            model_report[model] = {
                "near_mean_absolute_log_error": mean(before),
                "far_mean_absolute_log_error": mean(after),
                "mean_within_animal_error_change": mean(drift),
                "unmatched_difference_of_means": (
                    mean([x[i] for x in far_observed]) - mean([x[i] for x in near_observed])
                ),
                "animals_with_increased_error": sum(x > 0 for x in drift),
            }
        report.append(base | {"status": "retrospective-observations-only", "models": model_report})
    return report
