#!/usr/bin/env python3
"""Check an independently pinned PBPK numerical receipt without invoking any solver."""
import argparse
import base64
import binascii
import json
import math
from pathlib import Path
import re
import runpy
import sys


KIT = runpy.run_path(str(Path(__file__).with_name("p01-offline-kit.py")))
R = KIT["require"]
SCOPE = "fictional-numerical-reference-only"
MODEL = "29f3feccb710c0c4c9e832da89c63b68d8c356809dd12fdc6f1d585d679a0fe9"
INIT = (1., 0., 0., 0.)
CHANNELS = ("venous-plasma", "arterial-plasma", "liver-plasma", "liver-cell")
DIGEST = re.compile(r"[0-9a-f]{64}")
BASE = {"schema", "scope", "revision", "kit_sha256", "runtime_sha256", "binary_sha256",
        "request_sha256", "model_sha256", "preflight", "native_executed", "clinical_validation",
        "administration_simulated", "includes_vendor_assets", "release_authorized"}
EXTRA = {"result_sha256", "exact_process_repeats", "result_base64"}


def profile_pair(request):
    found = re.fullmatch(rb"simumonde-pbpk-reference-pair-v1\nreference-circulation-permille\t"
                         rb"([1-9][0-9]{2,3})\nalternate-circulation-permille\t([1-9][0-9]{2,3})\n", request)
    R(found is not None, "invalid reference request")
    pair = tuple(map(int, found.groups()))
    R(pair[0] != pair[1] and all(850 <= value <= 1150 for value in pair),
      "invalid abstract profiles")
    return pair


def observations(raw, pair, channels=()):
    R(0 < len(raw) <= 20 * 1024 and raw.isascii() and raw.endswith(b"\n"),
      "incorrect normalized record byte envelope")
    rows = raw.decode("ascii").split("\n")[:-1]
    R(len(rows) == 85 and rows[0] == f"simumonde-pbpk-reference-native-v1\t2.11.0\t{MODEL}\t{SCOPE}"
      and rows[1] == "columns\tprofile\thalf-model-minute\tcvode-4-normalized\trk45-4-normalized"
      and rows[-1] == "complete\t82\tno-patient-treatment-or-outcomes", "incorrect record envelope")
    maximum, distinct, data = 0., False, []
    series = {index: [] for index in channels}
    for arm, scale in enumerate(pair):
        changed = False
        for step in range(41):
            values = rows[2 + arm * 41 + step].split("\t")
            R(len(values) == 11 and values[:3] == ["row", str(scale), str(step)]
              and all(len(v) <= 32 for v in values[3:]), "incorrect sample grid")
            fields = tuple(map(float, values[3:]))
            R(all(math.isfinite(v) and -1e-9 <= v < 16 for v in fields), "invalid observation")
            a, b = fields[:4], fields[4:]
            maximum = max(maximum, *(abs(x-y) for x, y in zip(a, b)))
            R(maximum <= 2e-6 and (step != 0 or a == b == INIT), "numerical comparison differs")
            changed |= any(abs(x-y) > 2e-6 for x, y in zip(a, INIT))
            for index in channels:
                series[index].append({"branch": ("reference", "alternate")[arm], "profile_permille": scale,
                                      "half_model_minute": step, "cvode": a[index], "rk45": b[index]})
            if arm == 0:
                data.append(a)
            else:
                distinct |= any(abs(x-y) > 2e-6 for x, y in zip(a, data[step]))
        R(changed, "missing reference dynamics")
    R(distinct, "reference branches do not differ")
    return maximum, series


def linear_areas(values):
    """Integrate a sampled series at 0.5 model-minute intervals.

    Return the positive area and the magnitude of the negative area for the
    piecewise-linear interpolant. These are sample summaries, not solver
    integrals. Split intervals that cross zero rather than taking their net.
    """
    positive, negative = [], []
    for left, right in zip(values, values[1:]):
        if left >= 0. and right >= 0.:
            positive.append((left + right) * 0.25)
        elif left <= 0. and right <= 0.:
            negative.append(-(left + right) * 0.25)
        else:
            width = abs(left) + abs(right)
            up, down = max(left, right), -min(left, right)
            positive.append(0.25 * up * (up / width))
            negative.append(0.25 * down * (down / width))
    return math.fsum(positive), math.fsum(negative)


def solver_contrast(reference, alternate):
    """Reduce an already validated pair of complete normalized series."""
    delta = [alt - ref for ref, alt in zip(reference, alternate, strict=True)]
    peak = max(range(len(delta)), key=lambda index: abs(delta[index]))
    high, low = linear_areas(delta)
    ref_high, ref_low = linear_areas(reference)
    alt_high, alt_low = linear_areas(alternate)
    return {
        "reference_integral": ref_high - ref_low,
        "alternate_integral": alt_high - alt_low,
        "alt_minus_ref_integral": high - low,
        "positive_difference_integral": high,
        "negative_difference_integral_magnitude": low,
        "largest_absolute_difference_sample": {
            "half_model_minute": peak,
            "alt_minus_ref": delta[peak] if delta[peak] else 0.,
        },
    }


def contrast_report(channel, pair, series):
    reference, alternate = series[:41], series[41:]
    solver = {}
    differences = {}
    for algorithm in ("cvode", "rk45"):
        a = [sample[algorithm] for sample in reference]
        b = [sample[algorithm] for sample in alternate]
        differences[algorithm] = [alt - ref for ref, alt in zip(a, b, strict=True)]
        solver[algorithm] = solver_contrast(a, b)
    maximum_gap = max(abs(a - b) for a, b in zip(differences["cvode"], differences["rk45"], strict=True))
    return {
        "schema": "simumonde-pbpk-sampled-contrast-v1",
        "channel": channel,
        "orientation": "alternate-minus-reference",
        "profile_permille": {"reference": pair[0], "alternate": pair[1]},
        "half_model_minute_grid": {"first": 0, "last": 40, "intervals": 40},
        "value_unit": "normalized-ratio",
        "integral_unit": "normalized-ratio-model-minute",
        "integral_method": "piecewise-linear-samples",
        "solvers": solver,
        "maximum_pointwise_solver_difference_gap": maximum_gap,
        "clinical_inference_supported": False,
    }


def verified(raw, pin, kit_pin, revision, request, require_run, channel=None, contrast=None):
    R(DIGEST.fullmatch(pin) and KIT["sha"](raw) == pin, "receipt digest mismatch")
    R(DIGEST.fullmatch(kit_pin) and KIT["REVISION"].fullmatch(revision), "invalid independent build pins")
    R(channel is None or contrast is None, "choose either a series or a contrast")
    selected = channel if channel is not None else contrast
    R(selected is None or selected in CHANNELS or contrast == "all", "unknown numerical channel")
    indices = range(len(CHANNELS)) if contrast == "all" else (() if selected is None else (CHANNELS.index(selected),))
    pair = profile_pair(request)
    row = json.loads(raw.decode("ascii"))
    R(type(row) is dict and KIT["canonical"](row) == raw, "noncanonical receipt")
    ran = row.get("native_executed")
    R(type(ran) is bool and (ran or not (require_run or selected is not None)), "receipt does not record a native run")
    R(set(row) == (BASE | (EXTRA if ran else set())), "unexpected receipt fields")
    R(row["schema"] == "simumonde-p01-published-pbpk-kit-receipt-v1" and row["scope"] == SCOPE
      and row["revision"] == revision and row["kit_sha256"] == kit_pin
      and row["request_sha256"] == KIT["sha"](request) and row["model_sha256"] == MODEL
      and all(row[x] is False for x in ("clinical_validation", "administration_simulated",
                                        "includes_vendor_assets", "release_authorized"))
      and all(isinstance(row[x], str) and DIGEST.fullmatch(row[x]) for x in ("runtime_sha256", "binary_sha256")),
      "receipt did not bind the required nonclinical scope and identity")
    header = f"simumonde-pbpk-reference-preflight-v1\t{SCOPE}\t{MODEL}\t{pair[0]}\t{pair[1]}\tnot-executed"
    R(row["preflight"] == header, "receipt does not match the requested profiles")
    result = {"schema": "simumonde-pbpk-verified-receipt-v1", "receipt_sha256": pin,
              "native_execution_recorded": ran, "solver_executed_by_verifier": False,
              "clinical_validation": False, "authentic_execution_established": False}
    if ran:
        wire = base64.b64decode(row["result_base64"], validate=True)
        R(base64.b64encode(wire).decode("ascii") == row["result_base64"]
          and KIT["sha"](wire) == row["result_sha256"]
          and type(row["exact_process_repeats"]) is int and row["exact_process_repeats"] == 2,
          "normalized result digest or repeat record mismatch")
        maximum, series = observations(wire, pair, indices)
        result.update(compared_values=328, maximum_normalized_difference=maximum)
        if channel is not None:
            result["projection"] = {"channel": channel, "unit": "normalized-ratio",
                                    "source_clock": "half-model-minute", "samples": series[indices[0]]}
        if contrast == "all":
            result["contrasts"] = {
                "schema": "simumonde-pbpk-sampled-contrast-set-v1",
                "channels": [contrast_report(CHANNELS[index], pair, series[index]) for index in indices],
            }
        elif contrast is not None:
            result["contrast"] = contrast_report(contrast, pair, series[indices[0]])
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("receipt", type=Path)
    parser.add_argument("--receipt-sha256", required=True)
    parser.add_argument("--kit-sha256", required=True)
    parser.add_argument("--expect-revision", required=True)
    parser.add_argument("--request", type=Path, required=True)
    parser.add_argument("--require-native", action="store_true")
    view = parser.add_mutually_exclusive_group()
    view.add_argument("--channel", choices=CHANNELS,
                      help="include one verified normalized numerical series; requires a native record")
    view.add_argument("--contrast", choices=(*CHANNELS, "all"),
                      help="summarize the two verified sampled branches for one or all channels; requires a native record")
    args = parser.parse_args()
    try:
        result = verified(KIT["read_regular"](args.receipt, 48 * 1024), args.receipt_sha256,
                          args.kit_sha256, args.expect_revision,
                          KIT["read_regular"](args.request, 192), args.require_native, args.channel, args.contrast)
    except (OSError, ValueError, TypeError, RecursionError, binascii.Error) as error:
        parser.exit(2, f"PBPK receipt refused: {error}\n")
    sys.stdout.buffer.write(KIT["canonical"](result))


if __name__ == "__main__":
    main()
