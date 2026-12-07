#!/usr/bin/env python3
"""Check an anonymous fictional target against a finite PBPK benchmark grid."""

import argparse
import binascii
import json
import math
from pathlib import Path
import re
import runpy
import sys

RECEIPT = runpy.run_path(str(Path(__file__).with_name("verify-pbpk-reference-receipt.py")))
KIT = RECEIPT["KIT"]
R = RECEIPT["R"]
CHANNELS = RECEIPT["CHANNELS"]
SCOPE = RECEIPT["SCOPE"]
FORMAT = "simumonde-pbpk-synthetic-target-v1"
TARGET_LIMIT = 8192
MAX_ROWS = 32
DECIMAL = re.compile(r"(?:0|[1-9][0-9]?)(?:\.[0-9]{1,14})?(?:e-[1-9][0-9]?)?", re.ASCII)


def parse_target(raw):
    R(0 < len(raw) <= TARGET_LIMIT and raw.isascii() and raw.endswith(b"\n"),
      "invalid synthetic target envelope")
    lines = raw.decode("ascii").split("\n")[:-1]
    R(6 <= len(lines) <= 4 + MAX_ROWS
      and lines[:2] == [FORMAT, f"scope\t{SCOPE}"]
      and lines[3] == "channel\thalf-model-minute\tnormalized-ratio",
      "invalid synthetic target schema or sample count")
    tolerance = re.fullmatch(r"maximum-error-ppm\t([1-9][0-9]{0,6})", lines[2])
    R(tolerance is not None, "invalid declared error tolerance")
    limit = int(tolerance[1])
    R(limit <= 1000000, "declared error tolerance exceeds the numerical bound")
    previous, out = (-1, -1), []
    for line in lines[4:]:
        pieces = line.split("\t")
        R(len(pieces) == 3, "invalid synthetic observation row")
        channel, step, sample = pieces
        R(channel in CHANNELS and re.fullmatch(r"0|[1-9][0-9]?", step)
          and DECIMAL.fullmatch(sample), "invalid observation channel, grid or scalar")
        index, coordinate, value = CHANNELS.index(channel), int(step), float(sample)
        R(coordinate <= 40 and (index, coordinate) > previous and 0 <= value < 16,
          "invalid or duplicate observation on the fixed grid")
        previous = (index, coordinate)
        out.append((channel, coordinate, value))
    R(any(coordinate != 0 for _, coordinate, _ in out), "target must include dynamics")
    return limit, out


def evaluate(tolerance_ppm, observations, candidate_table):
    """Check all four explicit candidates; never extrapolate or rank patients."""
    limit = tolerance_ppm / 1000000
    summaries, accepted, sensitive = [], [], []
    for profile, table in sorted(candidate_table.items()):
        stats = {}
        for j, solver in enumerate(("cvode", "rk45")):
            residuals = [table[channel, step][j] - target for channel, step, target in observations]
            maximum = max(map(abs, residuals))
            stats[solver] = {
                "maximum_absolute_residual": maximum,
                "root_mean_square_residual": math.sqrt(math.fsum(d*d for d in residuals) / len(residuals)),
                "within_declared_maximum": maximum <= limit,
            }
        a, b = [v["within_declared_maximum"] for v in stats.values()]
        if a and b:
            accepted.append(profile)
        if a != b:
            sensitive.append(profile)
        summaries.append({"abstract_profile_permille": profile, "solvers": stats})
    if sensitive:
        outcome = "solver-sensitive-within-grid"
    elif len(accepted) > 1:
        outcome = "ambiguous-within-grid"
    elif len(accepted) == 1:
        outcome = "unique-within-supplied-grid"
    else:
        outcome = "no-match-within-grid"
    return {
        "schema": "simumonde-pbpk-synthetic-target-comparison-v1",
        "scope": SCOPE,
        "observations": len(observations),
        "maximum_error_ppm": tolerance_ppm,
        "candidates": summaries,
        "outcome": outcome,
        "selected_abstract_profile_permille": accepted[0] if outcome == "unique-within-supplied-grid" else None,
        "solver_sensitive_profiles": sensitive,
        "off_grid_search": False,
        "clinical_validation": False,
        "clinical_inference_supported": False,
    }


def compare(target, target_pin, sources, kit_pin, revision):
    R(RECEIPT["DIGEST"].fullmatch(target_pin) and KIT["sha"](target) == target_pin,
      "synthetic target digest mismatch")
    R(len(sources) == 2, "exactly two independently pinned native receipts are required")
    limit, rows = parse_target(target)
    channels = [channel for channel in CHANNELS if any(row[0] == channel for row in rows)]
    table, inputs, runtime_identity = {}, [], None
    for raw, pin, request in sources:
        pair = RECEIPT["profile_pair"](request)
        R(not any(profile in table for profile in pair), "candidate grid repeats an abstract profile")
        slab = {profile: {} for profile in pair}
        for channel in channels:
            proof = RECEIPT["verified"](raw, pin, kit_pin, revision, request, True, channel)
            for cell in proof["projection"]["samples"]:
                slab[cell["profile_permille"]][channel, cell["half_model_minute"]] = (cell["cvode"], cell["rk45"])
        row = json.loads(raw.decode("ascii"))
        identity = (row["runtime_sha256"], row["binary_sha256"])
        R(runtime_identity is None or runtime_identity == identity, "candidate receipts do not declare the same runtime")
        runtime_identity = identity
        inputs.append({"receipt_sha256": pin, "request_sha256": row["request_sha256"],
                       "abstract_profiles_permille": list(pair)})
        table.update(slab)
    result = evaluate(limit, rows, table)
    result.update(model_sha256=RECEIPT["MODEL"], target_sha256=target_pin, kit_sha256=kit_pin,
                  revision=revision, sources=sorted(inputs, key=lambda x: x["abstract_profiles_permille"]),
                  solver_executed_by_comparison=False, authentic_execution_established=False)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", required=True, type=Path)
    parser.add_argument("--target-sha256", required=True)
    parser.add_argument("--source", nargs=3, action="append", required=True, metavar=("RECEIPT", "SHA256", "REQUEST"))
    parser.add_argument("--kit-sha256", required=True)
    parser.add_argument("--expect-revision", required=True)
    args = parser.parse_args()
    try:
        R(len(args.source) == 2, "exactly two independently pinned native receipts are required")
        sources = [(KIT["read_regular"](Path(receipt), 48 * 1024), pin,
                    KIT["read_regular"](Path(request), 192)) for receipt, pin, request in args.source]
        output = compare(KIT["read_regular"](args.target, TARGET_LIMIT), args.target_sha256,
                         sources, args.kit_sha256, args.expect_revision)
    except (OSError, ValueError, TypeError, RecursionError, binascii.Error) as error:
        parser.exit(2, f"PBPK target comparison refused: {error}\n")
    sys.stdout.buffer.write(KIT["canonical"](output))


if __name__ == "__main__":
    main()
