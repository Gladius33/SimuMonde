"""Offline cross-cohort diagnostics; never used by native model selection."""
from dataclasses import dataclass
from math import fsum, isfinite, log

from audit_llc import MAX_FUTURE_DAYS
from growth_models import DECAY_GRID, FIT_POINTS, fit_growth

DECAYS = (0.0,) + DECAY_GRID
MEASUREMENT_LIMIT = 5000
ANIMAL_LIMIT = 128


@dataclass(frozen=True)
class AnimalSplit:
    prefix: tuple
    heldout: tuple

    def __post_init__(self):
        if (len(self.prefix) != FIT_POINTS
                or not 1 <= len(self.heldout) <= MAX_FUTURE_DAYS
                or type(self.prefix) is not tuple or type(self.heldout) is not tuple):
            raise ValueError("invalid bounded prefix or held-out count")
        points = self.prefix + self.heldout
        for row in points:
            if type(row) is not tuple or len(row) != 2:
                raise ValueError("expected an immutable day-volume pair")
            day, volume = row
            if (type(day) is not int or not 1 <= day <= 30
                    or type(volume) not in (int, float)
                    or not 0 < volume <= MEASUREMENT_LIMIT or not isfinite(volume)):
                raise ValueError("measurement outside the bounded audit")
        if (any(a[0] >= b[0] for a, b in zip(points, points[1:]))
                or self.heldout[-1][0] - self.prefix[-1][0] > MAX_FUTURE_DAYS):
            raise ValueError("held-out days must follow the fit window in order")


def mean(values):
    return fsum(values) / len(values)


def errors(animal, decay):
    if decay not in DECAYS:
        raise ValueError("curvature is outside the fixed audit grid")
    model = fit_growth(animal.prefix, (decay,))
    return tuple(abs(model.predicted_log_volume(day) - log(volume))
                 for day, volume in animal.heldout)


def choose_source_decay(source):
    """Choose one shared curvature from a source cohort only. No target data."""
    if not 2 <= len(source) <= ANIMAL_LIMIT:
        raise ValueError("invalid source cohort size")
    # The curve's intercept and slope are always fit per animal to its prefix.
    # Held-out source observations tune only a single shared grid coordinate.
    ranked = [(mean([mean(errors(animal, decay)) for animal in source]), decay) for decay in DECAYS]
    loss, decay = min(ranked)  # on an exact tie prefer lower curvature
    return {"selected_decay_per_day": decay, "source_mean_abs_log_error": loss,
            "source_animals": len(source), "grid_candidates": len(DECAYS)}


def compare_on_target(target, decay):
    """Apply a fixed curvature unchanged; compare on the identical target rows."""
    if not 2 <= len(target) <= ANIMAL_LIMIT:
        raise ValueError("invalid target cohort size")
    by_horizon = {day: [] for day in range(1, MAX_FUTURE_DAYS + 1)}
    by_animal = []
    for animal in target:
        transferred = errors(animal, decay)
        exponential = errors(animal, 0.0)
        adaptive = fit_growth(animal.prefix, DECAYS)
        baseline = tuple(abs(adaptive.predicted_log_volume(day) - log(volume))
                         for day, volume in animal.heldout)
        rows = list(zip(transferred, exponential, baseline, strict=True))
        by_animal.append(rows)
        for ((day, _), row) in zip(animal.heldout, rows, strict=True):
            by_horizon[day - animal.prefix[-1][0]].append(row)
    labels = ("source_fixed_decay", "exponential", "individual_prefix_grid")
    per_animal = {name: mean([mean([row[i] for row in rows]) for rows in by_animal])
                  for i, name in enumerate(labels)}
    horizons = {}
    for day, rows in by_horizon.items():
        horizons[str(day)] = {
            "observations": len(rows),
            "mean_abs_log_error": ({name: mean([row[i] for row in rows])
                                    for i, name in enumerate(labels)} if rows else None),
        }
    return {
        "target_animals": len(by_animal),
        "target_observations": sum(map(len, by_animal)),
        "mean_per_animal_abs_log_error": per_animal,
        "fixed_minus_exponential_per_animal": per_animal[labels[0]] - per_animal[labels[1]],
        "by_observed_day": horizons,
    }


def transfer(source, target):
    policy = choose_source_decay(source)
    scores = compare_on_target(target, policy["selected_decay_per_day"])
    return {"source_policy": policy, "target_diagnostics": scores,
            "target_outcomes_used_to_tune_source_policy": False}
