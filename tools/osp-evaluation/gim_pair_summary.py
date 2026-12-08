"""Numerical summaries of paired synthetic model output, not patient data."""
import math

from gim_sealed_reference import require


def paired_deltas(control, event, points):
    """Form event minus control on an already verified common minute grid."""
    require(type(points) is int and 2 <= points <= 351 and len(control) == len(event) == points)
    require(all(type(v) in (float, int) and math.isfinite(v) and v >= 0
                for v in (*control, *event)))
    values = tuple(b - a for a, b in zip(control, event, strict=True))
    require(all(math.isfinite(v) for v in values))
    require(math.isclose(control[0], event[0], abs_tol=1e-12, rel_tol=1e-9))
    return values


def sampled_delta_bounds(values):
    """Return observed extrema (first minute on ties) and end difference."""
    lo = min(range(len(values)), key=values.__getitem__)
    hi = max(range(len(values)), key=values.__getitem__)
    return {"minimum": {"minute": lo, "difference": values[lo]},
            "maximum": {"minute": hi, "difference": values[hi]},
            "final": {"minute": len(values) - 1, "difference": values[-1]}}


def integrated_delta_area(values):
    """Areas above and below zero on the piecewise-linear minute grid."""
    positive = []
    negative = []
    for left, right in zip(values, values[1:]):
        if left >= 0 and right >= 0:
            positive.append(left * 0.5 + right * 0.5)
        elif left <= 0 and right <= 0:
            negative.append(-left * 0.5 - right * 0.5)
        else:
            a, b = max(left, right), -min(left, right)
            # Scale before summing the endpoints. Never multiply two magnitudes.
            scale = max(a, b)
            denominator = a / scale + b / scale
            positive.append(a * 0.5 * ((a / scale) / denominator))
            negative.append(b * 0.5 * ((b / scale) / denominator))
    try:
        above, below = math.fsum(positive), math.fsum(negative)
    except OverflowError as exc:
        raise ValueError("unrepresentable virtual model difference area") from exc
    require(math.isfinite(above) and math.isfinite(below))
    return {"above_zero": above, "below_zero_magnitude": below,
            "signed_net": above - below}
