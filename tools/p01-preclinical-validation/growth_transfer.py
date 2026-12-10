"""Offline empirical transfer checks for two pinned animal cohorts only."""
import math
from dataclasses import dataclass

from audit_ebos import MODELS
from audit_llc import MAX_FUTURE_DAYS
from growth_models import DECAY_GRID, fit_growth


@dataclass(frozen=True)
class SubjectErrors:
    group: str
    horizons: tuple[int, ...]
    by_model: dict[str, tuple[float, ...]]


def subject_errors(group, prefix, later):
    """Fit on the five initial records only; retain one error per observed day."""
    a = fit_growth(prefix, (0.0,))
    b = fit_growth(prefix, (0.0,) + DECAY_GRID)
    origin = prefix[-1][0]
    horizons = tuple(day - origin for day, _ in later)
    if not horizons or tuple(sorted(set(horizons))) != horizons or not all(
        type(d) is int and 1 <= d <= MAX_FUTURE_DAYS for d in horizons
    ):
        raise ValueError("expected ordered, distinct observed holdout days")
    if any(type(volume) not in (int, float) or not math.isfinite(volume)
           or not 0 < volume <= 5000 for _, volume in later):
        raise ValueError("holdout observation outside offline bounds")
    errors = {name: [] for name in MODELS}
    for day, volume in later:
        actual = math.log(volume)
        forecasts = math.log(prefix[-1][1]), a.predicted_log_volume(day), b.predicted_log_volume(day)
        for name, value in zip(MODELS, forecasts):
            errors[name].append(abs(value - actual))
    return SubjectErrors(group, horizons, {k: tuple(v) for k, v in errors.items()})


def calibration_radius(calibration, model):
    """Use one score per animal, the worst error on its observed holdout days."""
    scores = sorted(max(row.by_model[model]) for row in calibration)
    # Exact ceil(0.90 * (n + 1)), one based. Never clamp a missing rank.
    n = len(scores)
    rank = (9 * (n + 1) + 9) // 10
    if rank > n:
        return None
    return {"animals": n, "rank_one_based": rank, "radius_log_volume": scores[rank - 1]}


def coverage(rows, model, radius):
    """Count complete observed curves and separately report observation days."""
    by_day = {d: {"observations": 0, "inside": 0} for d in range(1, MAX_FUTURE_DAYS + 1)}
    animals_inside = 0
    for row in rows:
        inside = [value <= radius for value in row.by_model[model]]
        if not inside or len(inside) != len(row.horizons):
            raise ValueError("invalid observed error series")
        animals_inside += all(inside)
        for day, included in zip(row.horizons, inside):
            by_day[day]["observations"] += 1
            by_day[day]["inside"] += included
    return {"animals": len(rows), "animals_all_observed_days_inside": animals_inside,
            "by_day_from_last_fit_measurement": {str(k): v for k, v in by_day.items()}}


def evaluate_transfer(calibration, target):
    """Apply the original source radius unchanged to the entire other cohort."""
    if not target:
        raise ValueError("no eligible target animals")
    groups = {}
    for trial in target:
        groups.setdefault(trial.group, []).append(trial)
    results = {}
    for model in MODELS:
        bound = calibration_radius(calibration, model)
        if bound is None:
            results[model] = {"status": "insufficient-calibration-animals"}
            continue
        radius = bound["radius_log_volume"]
        results[model] = {
            "status": "empirical-only",
            "source_calibration": bound,
            "target_observed": coverage(target, model, radius),
            "target_by_experiment": {
                key: coverage(rows, model, radius) for key, rows in sorted(groups.items())
            },
        }
    source_days = sorted({day for row in calibration for day in row.horizons})
    target_days = sorted({day for row in target for day in row.horizons})
    return {"source_observed_days": source_days, "target_observed_days": target_days,
            "target_days_absent_from_source": sorted(set(target_days) - set(source_days)),
            "models": results}


def day_specific_transfer(calibration, target):
    """Use only the source and target observations at the same measured day."""
    def on_day(rows, day):
        return [SubjectErrors(row.group, (day,), {model: (values[index],)
                for model, values in row.by_model.items()})
                for row in rows if day in row.horizons
                for index in (row.horizons.index(day),)]

    results = []
    for day in range(1, MAX_FUTURE_DAYS + 1):
        source, receiver = on_day(calibration, day), on_day(target, day)
        result = {"day_from_last_fit_measurement": day, "source_animals": len(source),
                  "target_animals": len(receiver)}
        if not receiver:
            result["status"] = "no-observed-target-animals"
        else:
            report = evaluate_transfer(source, receiver)
            result.update(status="observed-target-animals", models=report["models"])
        results.append(result)
    return results


def schedule_specific_transfer(calibration, target):
    """Do not compare a source curve maximum to a different target schedule."""
    def by_schedule(rows):
        groups = {}
        for row in rows:
            groups.setdefault(row.horizons, []).append(row)
        return groups

    sources, targets = by_schedule(calibration), by_schedule(target)
    results = []
    for days in sorted(sources.keys() | targets.keys()):
        source, receiver = sources.get(days, []), targets.get(days, [])
        row = {"exact_observed_days": list(days), "source_animals": len(source),
               "target_animals": len(receiver)}
        if not receiver:
            row["status"] = "no-observed-target-animals"
        else:
            row.update(status="observed-target-animals",
                       models=evaluate_transfer(source, receiver)["models"])
        results.append(row)
    return results
