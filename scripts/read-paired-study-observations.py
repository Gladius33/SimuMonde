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


def project(raw, reviewed, recorded, label):
    audit = PAIR.audit(raw, reviewed, recorded)
    matching = [case for case in audit["cases"] if case["label"] == label]
    DOC.require(len(matching) == 1, "unknown authored case")
    selected = matching[0]
    # The shipped contracts already verified the full native trace schemas
    # at integration; reuse them rather than interpreting untyped columns.
    sys.path.insert(0, str(CONTRACTS))
    try:
        import exercise_pair_contract as exercise
        import quiet_pair_contract as quiet
    finally:
        sys.path.pop(0)
    provider_inputs = PAIR.provider_batches(raw)
    result = json.loads(recorded)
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
        lanes[provider] = {"revision": revision, "recorded_output_sha256": selected["output_sha256"][provider],
                           "units": units, "series": series}
    return {"schema": "simumonde-fictional-provider-study-observation-view-v1", "label": label,
            "model": selected["model"], "document_sha256": audit["document_sha256"],
            "plan_sha256": audit["plan_sha256"], "result_sha256": audit["result_sha256"], "lanes": lanes,
            "native_executed_by_reader": False, "computed_cross_provider_effect": False,
            "clinical_validation": False}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("document", type=Path)
    parser.add_argument("--case", required=True)
    parser.add_argument("--plan", type=Path, required=True)
    parser.add_argument("--result", type=Path, required=True)
    for name in ("document", "plan", "result"):
        parser.add_argument(f"--{name}-sha256", required=True)
    args = parser.parse_args()
    try:
        blobs = [DOC.read_pinned_batch_file(getattr(args, name), getattr(args, name + "_sha256"), limit)
                 for name, limit in (("document", DOC.LIMIT), ("plan", 132096), ("result", 557056))]
        result = project(*blobs, args.case)
    except (OSError, ValueError, TypeError, KeyError, RecursionError, ImportError, StopIteration):
        parser.exit(2, "paired fictional observation view refused\n")
    sys.stdout.buffer.write(DOC.canonical_batch(result))


if __name__ == "__main__":
    main()
