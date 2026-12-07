"""Small independent numerical references for an offline mouse-data audit only."""
import math
from dataclasses import dataclass

# Fixed before evaluating held-out rows. Zero is the nested exponential baseline.
DECAY_GRID = tuple(i / 1000 for i in range(5, 401, 5))
FIT_POINTS = 5


def basis(day, decay):
    return day if decay == 0 else -math.expm1(-decay * day) / decay


@dataclass(frozen=True)
class Fit:
    origin: int
    intercept: float
    slope: float
    decay: float
    loss: float

    def predicted_log_volume(self, day):
        if not self.origin <= day <= 30:
            raise ValueError("day outside the bounded offline audit")
        return self.intercept + self.slope * basis(day - self.origin, self.decay)


def fit_growth(prefix, candidates):
    if len(prefix) != FIT_POINTS:
        raise ValueError("fit requires exactly five chronological measurements")
    if any(not isinstance(day, int) or not 1 <= day <= 30 or
           not 0 < volume <= 5000 or not math.isfinite(volume) for day, volume in prefix):
        raise ValueError("measurement outside the bounded offline audit")
    if any(a[0] >= b[0] for a, b in zip(prefix, prefix[1:])):
        raise ValueError("days must be strictly increasing")
    origin = prefix[0][0]
    ys = [math.log(vol) for _, vol in prefix]
    mean_y = math.fsum(ys) / len(ys)
    best = None
    for decay in candidates:
        xs = [basis(day - origin, decay) for day, _ in prefix]
        mean_x = math.fsum(xs) / len(xs)
        slope = max(0.0, math.fsum((x - mean_x) * (y - mean_y) for x, y in zip(xs, ys))
                    / math.fsum((x - mean_x) ** 2 for x in xs))
        intercept = mean_y - slope * mean_x
        loss = math.fsum((y - (intercept + slope * x)) ** 2 for x, y in zip(xs, ys))
        candidate = Fit(origin, intercept, slope, decay, loss)
        if best is None or loss < best.loss:
            best = candidate
    if best is None:
        raise ValueError("no candidate provided")
    return best
