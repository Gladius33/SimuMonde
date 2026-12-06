"""Closed-form observable of a single educational, water-filled hydraulic fixture."""
from fractions import Fraction
import math

# Pinned published source case, SI throughout. No fitted values or values
# derived from a computed trace. Do not apply to a different configuration.
P0 = 101_325.0
DENSITY = 1000.0
V0 = 0.00085
V_INITIAL = 0.00097
COMPLIANCE = 1.0500862061839e-8
DRAIN_CONDUCTANCE = 8.1006650191331e-9
PEAK_INFLOW = 0.424
PERIOD = Fraction(5, 6)
DELAY = Fraction(7, 100)
ACTIVE = Fraction(1, 3)
END = Fraction(5)
SAMPLE_COUNT = 251
DECAY = DRAIN_CONDUCTANCE / COMPLIANCE
OMEGA = math.pi / float(ACTIVE)


def sample(time):
    """Return gauge pressure, outlet volume flow, absolute inlet/outlet pressure."""
    if type(time) is not Fraction or not 0 <= time <= END:
        raise ValueError("outside fixed educational oracle horizon")
    gauge = (V_INITIAL - V0) / COMPLIANCE * math.exp(-DECAY * float(time))
    scale = PEAK_INFLOW / (DENSITY * COMPLIANCE) / (DECAY**2 + OMEGA**2)
    for cycle in range(6):
        elapsed = time - (cycle * PERIOD + DELAY)
        if elapsed <= 0:
            break
        # Integrating e^{-a(u-s)} sin(omega*s) on one active segment, then
        # decaying its contribution over the remaining tail.
        active = float(min(elapsed, ACTIVE))
        tail = float(max(0, elapsed - ACTIVE))
        angle = OMEGA * active
        integral = (DECAY * math.sin(angle)
                    + OMEGA * (2 * math.sin(angle / 2)**2 + math.expm1(-DECAY * active)))
        gauge += scale * integral * math.exp(-DECAY * tail)
    return gauge, DRAIN_CONDUCTANCE * gauge, P0 + gauge, P0


def observation_grid():
    return tuple((i * 20, *sample(Fraction(i, 50))) for i in range(SAMPLE_COUNT))
