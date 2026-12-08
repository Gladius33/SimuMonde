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
