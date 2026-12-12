#!/usr/bin/env python3
"""Read recorded fictional observations from each provider without running it."""
import argparse
import importlib.util
import json
from pathlib import Path
import sys

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("_p01_paired", HERE / "compare-local-study-providers.py")
PAIR = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(PAIR)
DOC = PAIR.DOC
CONTRACTS = HERE.parent / "tools" / "pulse-evaluation"


def project(raw, reviewed, recorded, label, *, include_within_provider_differences=False):
    audit = PAIR.audit(raw, reviewed, recorded)
    return project_selected(audit, json.loads(recorded), PAIR.provider_batches(raw),
                            label, include_within_provider_differences)


MENU_SCHEMA = "simumonde-fictional-provider-study-multi-observation-view-v1"


def project_all(raw, reviewed, recorded, *, include_within_provider_differences=False):
    audit = PAIR.audit(raw, reviewed, recorded)
    recorded_result = json.loads(recorded)
    inputs = PAIR.provider_batches(raw)
    cases = []
    for case in audit["cases"]:
        with_difference = include_within_provider_differences and case["model"] == "shared-exercise-v1"
        view = project_selected(audit, recorded_result, inputs, case["label"], with_difference)
        cases.append(view)
    return {"schema": MENU_SCHEMA, "document_sha256": audit["document_sha256"],
            "plan_sha256": audit["plan_sha256"], "result_sha256": audit["result_sha256"],
            "cases": cases, "native_executed_by_reader": False,
            "computed_cross_provider_effect": False, "clinical_validation": False}


def project_selected(audit, result, provider_inputs, label, include_within_provider_differences):
    matching = [case for case in audit["cases"] if case["label"] == label]
    DOC.require(len(matching) == 1, "unknown authored case")
    selected = matching[0]
    if include_within_provider_differences:
        DOC.require(selected["model"] == "shared-exercise-v1",
                    "within-provider contrast requires two exercise arms")
    # The shipped contracts already verified the full native trace schemas
    # at integration; reuse them rather than interpreting untyped columns.
    sys.path.insert(0, str(CONTRACTS))
    try:
        import exercise_pair_contract as exercise
        import quiet_pair_contract as quiet
    finally:
        sys.path.pop(0)
    lanes = {}
    for provider in PAIR.PROVIDERS:
        _, jobs = DOC.batch_jobs(provider_inputs[provider])
        _, _, request, _ = next(job for job in jobs if job[0] == label)
        payload = request.split(b"\n\n", 1)[1]
        entry = next(row for row in result["lanes"][provider]["cases"] if row["label"] == label)
        trace = entry["receipt"]["rendered_output"].split("\n", 1)[1].encode("ascii")
        model = selected["model"]
        if model == "quiet-respiratory-grid-v1":
            grid = quiet.plan_offsets(payload)
            revision = quiet.check_trace(trace, grid, provider.encode("ascii"))
            units = {"respiratory_rate": "per-min", "tidal_volume": "mL", "derived_ventilation": "L/min"}
            samples = []
            for line in trace.decode("ascii").splitlines()[2:-1]:
                sample, native, rate, volume, ventilation = line.split("\t")
                samples.append({"sample_ms": int(sample), "native_s": native,
                                "respiratory_rate": rate, "tidal_volume": volume,
                                "derived_ventilation": ventilation})
            series = {"observed": samples}
        else:
            DOC.require(model == "shared-exercise-v1", "unknown observation contract")
            spec = exercise.plan(payload)
            revision, _ = exercise.check_trace(trace, spec, provider.encode("ascii"))
            units = {"heart_rate": "per-min", "respiratory_rate": "per-min", "mean_arterial_pressure": "mmHg"}
            series = {"reference": [], "exercise": []}
            for line in trace.decode("ascii").splitlines()[2 + len(spec[0]):]:
                _, arm, sample, native, heart, rate, pressure = line.split("\t")
                series[arm].append({"sample_ms": int(sample), "native_s": native,
                                    "heart_rate": heart, "respiratory_rate": rate,
                                    "mean_arterial_pressure": pressure})
        # check_trace has already recomputed every difference from the two
        # isolated arms and verified the input grid and intervention boundary.
        # Publish exactly the decimal text that passed that check, not a new
        # arithmetic convention or a difference between the two engines.
        if include_within_provider_differences:
            differences = []
            for line in trace.decode("ascii").splitlines()[2:2 + len(spec[0])]:
                _, sample, heart, rate, pressure = line.split("\t")
                differences.append({"sample_ms": int(sample), "heart_rate": heart,
                                    "respiratory_rate": rate, "mean_arterial_pressure": pressure})
            series["exercise_minus_reference"] = differences
        lanes[provider] = {"revision": revision, "recorded_output_sha256": selected["output_sha256"][provider],
                           "units": units, "series": series}
    view = {"schema": "simumonde-fictional-provider-study-observation-view-v1", "label": label,
            "model": selected["model"], "document_sha256": audit["document_sha256"],
            "plan_sha256": audit["plan_sha256"], "result_sha256": audit["result_sha256"], "lanes": lanes,
            "native_executed_by_reader": False, "computed_cross_provider_effect": False,
            "clinical_validation": False}
    if include_within_provider_differences:
        view["within_provider_difference"] = "exercise-minus-reference-on-authored-grid"
    return view



def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("document", type=Path)
    selection = parser.add_mutually_exclusive_group(required=True)
    selection.add_argument("--case")
    selection.add_argument("--all-cases", action="store_true")
    parser.add_argument("--include-within-provider-differences", action="store_true")
    parser.add_argument("--plan", type=Path, required=True)
    parser.add_argument("--result", type=Path, required=True)
    for name in ("document", "plan", "result"):
        parser.add_argument(f"--{name}-sha256", required=True)
    args = parser.parse_args()
    try:
        blobs = [DOC.read_pinned_batch_file(getattr(args, name), getattr(args, name + "_sha256"), limit)
                 for name, limit in (("document", DOC.LIMIT), ("plan", 132096), ("result", 557056))]
        options = {"include_within_provider_differences": args.include_within_provider_differences}
        result = project_all(*blobs, **options) if args.all_cases else project(*blobs, args.case, **options)
    except (OSError, ValueError, TypeError, KeyError, RecursionError, ImportError, StopIteration):
        parser.exit(2, "paired fictional observation view refused\n")
    sys.stdout.buffer.write(DOC.canonical_batch(result))


if __name__ == "__main__":
    main()
