"""Audit identified experimental mouse measurements; never used by the medical API."""
import argparse
import csv
import hashlib
import json
import math
import statistics
from pathlib import Path

from growth_models import DECAY_GRID, FIT_POINTS, fit_growth

REFERENCE_SHA256 = "66f30842f245550cee17ccb35026039097d1783e447b7565b427ba569272d492"
REFERENCE_DOI = "10.5281/zenodo.3572401"
FILE_LIMIT = 4096
MAX_FUTURE_DAYS = 5


def read_reference(path):
    with path.open("rb") as source:
        payload = source.read(FILE_LIMIT + 1)
    if len(payload) > FILE_LIMIT or hashlib.sha256(payload).hexdigest() != REFERENCE_SHA256:
        raise ValueError("input does not match the pinned public mouse-data revision")
    source = csv.reader(payload.decode("ascii").splitlines(), strict=True)
    if next(source, None) != ["ID", "Time", "Vol"]:
        raise ValueError("unexpected reference columns")
    subjects = {}
    for subject, day, volume in source:
        subject, day, volume = int(subject), int(day), float(volume)
        points = subjects.setdefault(subject, [])
        if not (1 <= subject <= 20 and 1 <= day <= 30 and 0 < volume <= 5000 and
                (not points or points[-1][0] < day)):
            raise ValueError("invalid subject, chronology or volume")
        points.append((day, volume))
    if set(subjects) != set(range(1, 21)) or sum(map(len, subjects.values())) != 173:
        raise ValueError("reference coverage mismatch")
    return subjects


def evaluate(subjects):
    errors = {name: {} for name in ("last-observation", "exponential", "gompertz-grid")}
    eligible_subjects = set()
    fitted = 0
    boundary = {"exponential": 0, "max-grid-decay": 0}
    for subject, points in sorted(subjects.items()):
        prefix = points[:FIT_POINTS]
        if len(points) <= FIT_POINTS:
            continue
        forecasts = [p for p in points[FIT_POINTS:] if p[0] - prefix[-1][0] <= MAX_FUTURE_DAYS]
        if not forecasts:
            continue
        exponential = fit_growth(prefix, (0.0,))
        bounded_family = fit_growth(prefix, (0.0,) + DECAY_GRID)
        fitted += 1
        boundary["exponential"] += bounded_family.decay == 0
        boundary["max-grid-decay"] += bounded_family.decay == DECAY_GRID[-1]
        for day, obs in forecasts:
            eligible_subjects.add(subject)
            horizon = day - prefix[-1][0]
            actual = math.log(obs)
            expected = (math.log(prefix[-1][1]), exponential.predicted_log_volume(day),
                        bounded_family.predicted_log_volume(day))
            for name, prediction in zip(errors, expected):
                errors[name].setdefault(horizon, []).append(abs(prediction - actual))

    def summarize(values):
        return {"n": len(values), "mae_log_volume": statistics.mean(values),
                "median_abs_log_volume": statistics.median(values)}

    return {
        "schema": "simumonde-offline-llc-forward-audit-v1",
        "scope": "experimental-mouse-natural-growth-only",
        "source_doi": REFERENCE_DOI,
        "source_sha256": REFERENCE_SHA256,
        "source_subjects": len(subjects),
        "source_measurements": sum(map(len, subjects.values())),
        "subjects_with_heldout_measurements": len(eligible_subjects),
        "fit_measurements_per_subject": FIT_POINTS,
        "max_future_days": MAX_FUTURE_DAYS,
        "heldout_observations": sum(map(len, errors["exponential"].values())),
        "gompertz_fit_boundaries": boundary,
        "fitted_subjects": fitted,
        "metrics": {name: {
            "overall": summarize([v for values in horizons.values() for v in values]),
            "by_day_from_last_fit_measurement": {
                str(h): summarize(values) for h, values in sorted(horizons.items())},
        } for name, horizons in errors.items()},
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path, help="author-supplied published reference file")
    args = parser.parse_args()
    try:
        receipt = evaluate(read_reference(args.reference))
    except (OSError, ValueError, UnicodeError, csv.Error) as err:
        parser.exit(1, f"Offline LLC audit refused: {err}\n")
    print(json.dumps(receipt, sort_keys=True, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
