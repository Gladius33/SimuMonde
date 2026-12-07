"""Cross-context check on a second published mouse cohort, not a medical model."""
import argparse
from collections import Counter, defaultdict
import json
import math
from pathlib import Path
from statistics import mean
import xml.etree.ElementTree as ET
import zipfile

from audit_llc import MAX_FUTURE_DAYS
from ebos_sheet import DAY_MARKERS, DOI, SHA256, read_controls
from growth_models import DECAY_GRID, FIT_POINTS, fit_growth

MODELS = ("last-observation", "exponential", "gompertz-grid")
MIN_SUBJECTS = 10


def organize_controls(rows):
    current = None
    ids = set()
    for study, group, subject, *values in rows:
        if group in DAY_MARKERS:
            days = tuple(v for v in values if v is not None)
            if (not isinstance(study, str) or not days or list(days) != sorted(set(days))
                    or not all(type(d) is int and 1 <= d <= 90 for d in days)
                    or tuple(values[:len(days)]) != days):
                raise ValueError("invalid study measurement days")
            current = study
            continue
        if group != "Vehicle" or current is None or type(subject) not in (str, int):
            raise ValueError("invalid control row identity")
        key = (current, subject)
        if key in ids or any(v is not None for v in values[len(days):]):
            raise ValueError("duplicate identity or measurement without an assigned day")
        ids.add(key)
        yield current, tuple(zip(days, values))


def select_points(samples):
    volumes = [v for _, v in samples if v is not None]
    if any(type(v) not in (int, float) for v in volumes):
        return "non_numeric_source_marker", None, None
    if any(not math.isfinite(v) or v < 0 for v in volumes):
        return "invalid_volume", None, None
    positive = [(d, v) for d, v in samples if v is not None and v > 0]
    if len(positive) <= FIT_POINTS:
        return "fewer_than_six_positive_measures", None, None
    origin = positive[0][0]
    # Translation changes neither fitted elapsed times nor observed horizons.
    prefix = [(d-origin+1, v) for d, v in positive[:FIT_POINTS]]
    later = [(d-origin+1, v) for d, v in positive[FIT_POINTS:]
             if d-positive[FIT_POINTS-1][0] <= MAX_FUTURE_DAYS]
    if not later:
        return "no_observed_horizon_in_days_1_to_5", None, None
    if any(d > 30 or v > 5000 for d, v in prefix+later):
        return "outside_published_audit_bounds", None, None
    return None, prefix, later


def evaluate(controls):
    by_study, observed, excluded, cohort = Counter(), Counter(), Counter(), Counter()
    subject_errors, measurements = defaultdict(list), defaultdict(list)
    for study, samples in controls:
        by_study[study] += 1
        reason, prefix, later = select_points(samples)
        if reason:
            excluded[reason] += 1
            continue
        fitted = [fit_growth(prefix, candidates) for candidates in [(0.0,), (0.0,) + DECAY_GRID]]
        cohort[study] += 1
        errors = defaultdict(list)
        for day, vol in later:
            observed[day - prefix[-1][0]] += 1
            predictions = [math.log(prefix[-1][1])] + [fit.predicted_log_volume(day) for fit in fitted]
            for name, predicted in zip(MODELS, predictions):
                error = abs(predicted - math.log(vol))
                measurements[name].append(error)
                errors[name].append(error)
        for name, values in errors.items():
            subject_errors[name].append(mean(values))
    n = sum(cohort.values())
    result = {
        "schema": "simumonde-offline-ebos-forward-audit-v1",
        "scope": "experimental-mouse-vehicle-primary-tumor-only",
        "source_doi": DOI,
        "source_sha256": SHA256,
        "vehicle_rows": sum(by_study.values()),
        "eligible_subjects": n,
        "eligible_by_experiment": dict(cohort),
        "excluded": dict(excluded),
        "heldout_observations": sum(observed.values()),
        "observations_by_day": dict(observed),
        "metrics": {},
        "status": "sufficient-for-cross-context-check" if n >= MIN_SUBJECTS else "insufficient-coverage",
    }
    if n >= MIN_SUBJECTS:
        result["metrics"] = {
            k: {"macro_subject_mae_log": mean(subject_errors[k]),
                "pooled_mae_log": mean(measurements[k])} for k in MODELS
        }
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("workbook", type=Path)
    args = parser.parse_args()
    try:
        result = evaluate(organize_controls(read_controls(args.workbook)))
    except (OSError, ValueError, ET.ParseError, zipfile.BadZipFile) as err:
        parser.exit(1, f"Offline external growth audit refused: {err}\n")
    print(json.dumps(result, indent=2, sort_keys=True, allow_nan=False))


if __name__ == "__main__":
    main()
