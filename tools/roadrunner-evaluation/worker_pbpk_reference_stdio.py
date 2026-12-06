#!/usr/bin/env python3
"""Private numerical reference for one operator-pinned published SBML model."""
import hashlib
import re
import sys
from pathlib import Path


SCHEMA = b"simumonde-pbpk-reference-pair-v1"
MODEL_SHA = "29f3feccb710c0c4c9e832da89c63b68d8c356809dd12fdc6f1d585d679a0fe9"
MODEL_BOUND = 1024 * 1024
SIGNALS = ["[Cve_icg]", "[Car_icg]", "[Cli_plasma_icg]", "[LI__icg]"]
SCALE = 0.01  # Numerical initial state perturbation, not an administration action.


def require(value):
    if not value:
        raise ValueError("invalid private numerical reference")


def parse(raw):
    labels = [b"reference-circulation-permille", b"alternate-circulation-permille"]
    rows = raw.split(b"\n")
    require(len(raw) <= 192 and len(rows) == 4 and rows[0] == SCHEMA and rows[3] == b"")
    out = []
    for row, label in zip(rows[1:3], labels):
        key, sep, value = row.partition(b"\t")
        require(sep and key == label and re.fullmatch(rb"[1-9][0-9]{2,3}", value))
        scale = int(value)
        require(850 <= scale <= 1150)
        out.append(scale)
    require(out[0] != out[1])
    return out


def model_source(path):
    with path.open("rb") as source:
        raw = source.read(MODEL_BOUND + 1)
    require(0 < len(raw) <= MODEL_BOUND and hashlib.sha256(raw).hexdigest() == MODEL_SHA
            and b"<!DOCTYPE" not in raw)
    return raw.decode("utf-8")


def measure(raw, profile, integrator):
    import numpy as np
    import roadrunner

    require(roadrunner.__version__ == "2.11.0")
    native = roadrunner.RoadRunner(raw)
    native.setIntegrator(integrator)
    native.integrator.variable_step_size = False
    native.integrator.maximum_time_step = 0.1
    if integrator == "cvode":
        native.integrator.relative_tolerance = 1e-10
        native.integrator.absolute_tolerance = 1e-11
    else:
        native.integrator.epsilon = 1e-10
    native["init(f_cardiac_output)"] = native["f_cardiac_output"] * profile / 1000
    native["init([Cve_icg])"] = SCALE
    grid = np.asarray(native.simulate(0, 20, 41, selections=["time", *SIGNALS]))
    require(grid.shape == (41, 5) and np.isfinite(grid).all()
            and np.array_equal(grid[:, 0], np.linspace(0, 20, 41)))
    measured = grid[:, 1:] / SCALE
    require(np.min(measured) >= -1e-9 and np.max(measured) < 16)
    return measured


def result(raw, pair):
    import numpy as np

    rows = [f"simumonde-pbpk-reference-native-v1\t2.11.0\t{MODEL_SHA}\tfictional-numerical-reference-only",
            "columns\tprofile\thalf-model-minute\tcvode-4-normalized\trk45-4-normalized"]
    for scale in pair:
        cvode, rk45 = (measure(raw, scale, name) for name in ("cvode", "rk45"))
        require(np.array_equal(cvode, measure(raw, scale, "cvode")))
        for step, (a, b) in enumerate(zip(cvode, rk45)):
            rows.append(f"row\t{scale}\t{step}\t" + "\t".join(f"{n:.17e}" for n in (*a, *b)))
    rows.append("complete\t82\tno-patient-treatment-or-outcomes")
    return "\n".join(rows) + "\n"


def main():
    try:
        require(len(sys.argv) == 2)
        pair = parse(sys.stdin.buffer.read(193))
        report = result(model_source(Path(sys.argv[1])), pair)
    except (OSError, ValueError, RuntimeError, ImportError, AttributeError):
        print("private-pbpk-reference-refused", file=sys.stderr)
        return 2
    sys.stdout.write(report)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
