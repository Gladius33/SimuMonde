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
