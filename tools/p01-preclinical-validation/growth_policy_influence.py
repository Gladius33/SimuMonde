"""Retrospective leave-one-source-animal-out diagnostics for frozen curvature."""

from collections import Counter
from math import fsum

from growth_frozen_decay import ANIMAL_LIMIT, DECAYS, errors, mean


def source_omission_policies(source):
    """Refit without each whole source animal; never use its omitted outcomes."""
    if type(source) is not tuple or not 3 <= len(source) <= ANIMAL_LIMIT:
        raise ValueError("need a bounded immutable cohort with at least three source animals")
    losses = [tuple(mean(errors(animal, decay)) for decay in DECAYS) for animal in source]
    full = min((mean([row[i] for row in losses]), decay) for i, decay in enumerate(DECAYS))
    # Sum retained losses directly rather than subtracting one rounded
    # aggregate, preserving the existing grid tie rule.
    scores = []
    selected = Counter()
    for omitted, row in enumerate(losses):
        _, decay, i = min(
            (fsum(r[i] for j, r in enumerate(losses) if j != omitted) / (len(losses) - 1), decay, i)
            for i, decay in enumerate(DECAYS)
        )
        selected[decay] += 1
        scores.append((row[i], row[0]))
    return {
        "source_animals": len(source),
        "full_source_decay": full[1],
        "retained_source_decays": tuple(sorted(selected.items())),
        "omitted_source_mean_error": mean([frozen for frozen, _ in scores]),
        "omitted_source_exponential_mean_error": mean([baseline for _, baseline in scores]),
    }


def target_policy_envelope(target, policies):
    """Use every source-selected policy unchanged on the same target animals."""
    from growth_frozen_decay import compare_on_target

    count = policies["source_animals"]
    decay_counts = policies["retained_source_decays"]
    if (type(count) is not int or not 3 <= count <= ANIMAL_LIMIT
            or type(decay_counts) is not tuple or not decay_counts
            or sum(n for _, n in decay_counts) != count
            or any(decay not in DECAYS or type(n) is not int or n <= 0
                   for decay, n in decay_counts)
            or tuple(sorted(set(decay for decay, _ in decay_counts)))
            != tuple(decay for decay, _ in decay_counts)):
        raise ValueError("invalid bounded source policy frequencies")
    rows = []
    for decay, n in decay_counts:
        row = compare_on_target(target, decay)
        paired = row["mean_per_animal_abs_log_error"]
        rows.append({
            "decay_per_day": decay, "source_omissions": n,
            "fixed_minus_exponential": paired["source_fixed_decay"] - paired["exponential"],
            "fixed_minus_prefix_grid": paired["source_fixed_decay"] - paired["individual_prefix_grid"],
        })
    ranges = {}
    for key in ("fixed_minus_exponential", "fixed_minus_prefix_grid"):
        values = [row[key] for row in rows]
        ranges[key] = {"minimum": min(values), "maximum": max(values),
                       "all_omitted_source_variants_improve": max(values) < 0}
    return {"target_animals": len(target),
            "target_observations": sum(len(a.heldout) for a in target),
            "error_delta_ranges": ranges, "policies": rows,
            "target_outcomes_used_to_tune_source_policy": False}
