#!/usr/bin/env python3
"""Compare a trusted local numerical receipt against independent deterministic solvers."""

import argparse
import base64
import hashlib
import json
from pathlib import Path
import runpy
import sys
import xml.etree.ElementTree as ET

from numerical_core import MAX_MODEL, MODEL, deterministic_benchmark, require, system_parts


TOLERANCE = 2e-6  # Same normalized agreement threshold as the original numerical receipt.
SOLVERS = {"numpy": "2.3.5", "scipy": "1.17.0"}


def projected_core(model, profile, algorithm, tolerance, np, integrate):
    amounts, derivative, observe = system_parts(model, profile)
    t = np.arange(41, dtype=float) / 2
    result = integrate(derivative, (0, 20), amounts, method=algorithm, t_eval=t,
                       rtol=tolerance, atol=tolerance / 100, max_step=.1)
    require(result.success and result.y.shape == (12, 41) and np.array_equal(result.t, t),
            "independent solver did not reach the full sample grid")
    data = np.asarray([observe(row) for row in result.y.T])
    require(data.shape == (41, 4) and np.isfinite(data).all()
            and np.array_equal(data[0], [1., 0., 0., 0.]), "unexpected initialized numerical reference")
    return data


def compare(model_raw, receipt_raw, result_digest, pair):
    model = deterministic_benchmark(model_raw)
    import numpy as np
    import scipy
    from scipy.integrate import solve_ivp

    require({"numpy": np.__version__, "scipy": scipy.__version__} == SOLVERS,
            "independent solver versions do not match the reviewed pin")
    rows = [r.split("\t") for r in receipt_raw.decode("ascii").splitlines()[2:-1]]
    require(len(rows) == 82, "invalid stored numeric grid")
    require(hashlib.sha256(receipt_raw).hexdigest() == result_digest, "numeric record digest mismatch")
    profiles = []
    for arm, scale in enumerate(pair):
        window = rows[41 * arm:41 * (arm + 1)]
        require(all(r[:3] == ["row", str(scale), str(step)] and len(r) == 11 for step, r in enumerate(window)),
                "stored numeric grid does not match the request")
        cvode = np.asarray([[float(x) for x in r[3:7]] for r in window])
        rk45 = np.asarray([[float(x) for x in r[7:11]] for r in window])
        default = projected_core(model, scale, "Radau", 5e-10, np, solve_ivp)
        refined = projected_core(model, scale, "Radau", 5e-12, np, solve_ivp)
        dop853 = projected_core(model, scale, "DOP853", 5e-12, np, solve_ivp)

        def difference(first, second):
            return float(np.max(np.abs(first - second)))

        distances = dict(radau_vs_cvode=difference(refined, cvode), radau_vs_rk45=difference(refined, rk45),
                         radau_refinement=difference(refined, default), radau_vs_dop853=difference(refined, dop853))
        require(all(0 <= number <= TOLERANCE for number in distances.values()),
                "independent numerical agreement exceeded the declared tolerance")
        profiles.append(dict(profile_permille=scale, samples=41, **distances))
    return {"schema": "simumonde-independent-pbpk-core-numerical-proof-v1",
            "model_sha256": MODEL, "pinned_numerical_result_sha256": result_digest,
            "maximum_normalized_abs_tolerance": TOLERANCE, "cells_per_comparison": 328,
            "solvers": SOLVERS, "profiles": profiles, "deterministic_core_only": True,
            "uncertainty_annotations_sampled": False, "administration_simulated": False,
            "clinical_validation": False, "clinical_outcomes": False}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--model", type=Path, required=True)
    parser.add_argument("--receipt", type=Path, required=True)
    parser.add_argument("--request", type=Path, required=True)
    parser.add_argument("--receipt-sha256", required=True)
    parser.add_argument("--kit-sha256", required=True)
    parser.add_argument("--expect-revision", required=True)
    args = parser.parse_args()
    trusted = Path(__file__).resolve().parents[2] / "scripts" / "verify-pbpk-reference-receipt.py"
    try:
        # Verify the existing provider receipt and the unchanged request before starting SciPy.
        verifier = runpy.run_path(str(trusted))
        read = verifier["KIT"]["read_regular"]
        receipt = read(args.receipt, 48 * 1024)
        request = read(args.request, 192)
        verifier["verified"](receipt, args.receipt_sha256, args.kit_sha256, args.expect_revision, request, True)
        decoded = json.loads(receipt.decode("ascii"))
        record = base64.b64decode(decoded["result_base64"], validate=True)
        proof = compare(read(args.model, MAX_MODEL), record, decoded["result_sha256"], verifier["profile_pair"](request))
        proof["source_receipt_sha256"] = args.receipt_sha256
        sys.stdout.buffer.write(verifier["KIT"]["canonical"](proof))
    except (OSError, ValueError, TypeError, ImportError, RuntimeError, RecursionError, KeyError, ET.ParseError,
            ArithmeticError) as error:
        parser.exit(2, f"independent numerical comparison refused: {error}\n")


if __name__ == "__main__":
    main()
