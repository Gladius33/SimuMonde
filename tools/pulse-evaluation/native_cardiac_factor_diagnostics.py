"""Decompose an observed Pulse model-output difference, without causal or clinical claims."""
from decimal import Decimal, localcontext
import re
import struct
import math

NUMBER = re.compile(r"[+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][+-]?[0-9]+)?")


def signal(raw):
    if not isinstance(raw, str) or len(raw)>32 or not NUMBER.fullmatch(raw):
        raise ValueError("unrecognized native factor signal")
    val = float(raw)
    if not math.isfinite(val) or val < 0:
        raise ValueError("invalid native factor signal")
    return Decimal(raw)


def bits(raw):
    return struct.pack(">d",float(raw))


def decompose(continuous, restored):
    """CO and HR × SV/1000 are L/min; HR is 1/min and SV is mL."""
    if len(continuous) != 3 or len(restored) != 3:
        raise ValueError("expected observed cardiac output, rate and stroke volume")
    co, hr, sv = map(signal,continuous)
    co2, hr2, sv2 = map(signal,restored)
    if hr <= 0 or hr2 <= 0:
        raise ValueError("native rate must be positive in this diagnostic")
    with localcontext() as ctx:
        ctx.prec = 70
        rate = (hr2-hr)*sv/1000
        stroke = hr2*(sv2-sv)/1000
        observed = co2-co
        own_a, own_b = co - hr*sv/1000, co2 - hr2*sv2/1000
        residual = observed-rate-stroke
    changed = [key for key,a,b in zip(("cardiac-output","heart-rate","stroke-volume"),continuous,restored,strict=True)
               if bits(a) != bits(b)]
    return {"changed": changed, "observed_flow_delta_l_min": str(observed),
            "rate_term_l_min": str(rate), "stroke_term_l_min": str(stroke),
            "unexplained_residual_l_min": str(residual),
            "continuous_product_residual_l_min": str(own_a),
            "restored_product_residual_l_min": str(own_b),
            "decomposition": "delta-rate-times-original-stroke-plus-restored-rate-times-delta-stroke",
            "model_cause_inferred": False, "clinical_validation": False}
