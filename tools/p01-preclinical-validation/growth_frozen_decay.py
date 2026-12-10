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
