#!/usr/bin/env python3
"""Compare already supported fictional study routes, never patient outcomes."""
import argparse
import hmac
import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import zipfile

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("_p01_document", HERE / "local-experiment-json.py")
DOC = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(DOC)
PROVIDERS = ("pulse-4.4.0", "biogears-8.2.0")
SCHEMA = "simumonde-fictional-provider-study-v1"
PLAN = "simumonde-fictional-provider-study-plan-v1"
MODELS = {"quiet-respiratory-grid-v1", "shared-exercise-v1"}


def provider_batches(raw):
    """Project the same authored cases into both existing, independent lanes."""
    study = DOC.bounded_batch_record(raw, DOC.LIMIT)
    DOC.require(set(study) == {"schema", "cases"} and study["schema"] == SCHEMA,
                "expected one canonical fictional two-provider study")
    cases = study["cases"]
    DOC.require(type(cases) is list and 2 <= len(cases) <= 4, "expected two to four cases")
    for row in cases:
        DOC.require(type(row) is dict and set(row) == {"label", "experiment"}, "invalid fictional case")
        c = row["experiment"]
        DOC.require(type(c) is dict and not ({"schema", "engine"} & set(c))
                    and c.get("model") in MODELS, "the case must select a jointly declared fictional model")
    lanes = {}
    for provider in PROVIDERS:
        lane = DOC.canonical_batch({"schema": DOC.BATCH_SCHEMA, "engine": provider,
            "cases": [{"label": row["label"], "experiment": {**row["experiment"],
                       "schema": DOC.SCHEMA, "engine": provider}} for row in cases]})
        DOC.batch_jobs(lane)
        lanes[provider] = lane
    return lanes


def review(args, raw, lanes):
    quiet = {key: None for key in DOC.OPERATORS}
    plans = []
    for provider in PROVIDERS:
        checked = DOC.preflight_batch(SimpleNamespace(**kit_settings(args), **quiet), lanes[provider])
        DOC.require(checked["engine"] == provider and checked["native_executed"] is False,
                    "provider preflight did not stay inert")
        plans.append(checked)
    DOC.require(plans[0]["installation"] == plans[1]["installation"],
                "both lanes must use the exact same verified kit")
    DOC.require([x["route"] for x in plans[0]["cases"]] == [x["route"] for x in plans[1]["cases"]],
                "the installed providers did not agree on the route of every authored case")
    return {"schema": PLAN, "document_sha256": DOC.digest(raw),
            "lanes": plans, "state_coupling": False, "native_executed": False,
            "clinical_validation": False, "delivery_authorized": False}


def kit_settings(args):
    return {k: getattr(args,k) for k in ("kit","kit_sha256","expect_revision")}


def operator_paths(args):
    opts = {
        provider: {k: getattr(args, prefix + "_" + k, None) for k in DOC.OPERATORS}
        for provider, prefix in zip(PROVIDERS, ("pulse", "biogears"), strict=True)
    }
    opts[PROVIDERS[1]]["biogears_libdir"] = args.biogears_libdir
    return opts


def check_operators(args, opts):
    """Check both providers' pinned bytes before invoking either provider."""
    router = DOC.load_router()
    _, blobs = router.KIT.check_kit(args.kit, args.kit_sha256, args.expect_revision, with_router=True)
    identities = {}
    with tempfile.TemporaryDirectory(prefix="simumonde-paired-operator-check-") as work:
        root = Path(work)
        kit = root / "kit"
        router.KIT.extract_fresh(kit, blobs)
        for i, provider in enumerate(PROVIDERS):
            runner = root / str(i)
            runner.mkdir(mode=0o700)
            _, identities[provider] = router.runtime_args(provider, SimpleNamespace(**opts[provider]), kit, runner)
    return identities


def run(args, raw, lanes, plan):
    approved = DOC.digest(DOC.canonical_batch(plan))
    DOC.require(type(args.expect_plan_sha256) is str and DOC.DIGEST.fullmatch(args.expect_plan_sha256)
                and hmac.compare_digest(approved, args.expect_plan_sha256),
                "two-provider execution requires the reviewed plan pin")
    opts = operator_paths(args)
    identities = check_operators(args, opts)
    results, audits = {}, {}
    for provider, review_lane in zip(PROVIDERS, plan["lanes"], strict=True):
        encoded = DOC.canonical_batch(review_lane)
        inner = SimpleNamespace(expect_batch_plan_sha256=DOC.digest(encoded), **kit_settings(args),
                                **opts[provider])
        result = DOC.execute_batch(inner, lanes[provider])
        audit = DOC.audit_batch_receipts(lanes[provider], encoded, result)
        DOC.require(audit["provider_identity"] == identities[provider],
                    "native output did not use the staged provider identity")
        results[provider] = json.loads(result)
        audits[provider] = audit
    aligned = align_cases(audits)
    return {"schema": "simumonde-fictional-provider-study-result-v1",
            "plan_sha256": approved, "document_sha256": DOC.digest(raw),
            "cases": aligned, "lanes": results, "native_executed": True,
            "state_coupling": False, "provider_fallback": False, "clinical_validation": False,
            "numerical_equivalence_established": False, "delivery_authorized": False}


def align_cases(audits):
    left, right = (audits[provider]["cases"] for provider in PROVIDERS)
    aligned = []
    for a, b in zip(left, right, strict=True):
        DOC.require((a["label"], a["model"], a["route"]) == (b["label"], b["model"], b["route"]),
                    "providers did not return the same authored case ordering")
        aligned.append({"label": a["label"], "model": a["model"], "route": a["route"],
                        "output_sha256": dict(zip(PROVIDERS, (a["output_sha256"], b["output_sha256"]), strict=True))})
    return aligned


def audit(raw, reviewed, recorded):
    """Audit the stored pair without the kit, binaries, or provider state."""
    lanes = provider_batches(raw)
    plan = DOC.bounded_batch_record(reviewed, 132096)
    result = DOC.bounded_batch_record(recorded, 557056)
    flags = {"state_coupling": False, "native_executed": False,
             "clinical_validation": False, "delivery_authorized": False}
    document_sha256 = DOC.digest(raw)
    DOC.require(type(plan.get("lanes")) is list and len(plan["lanes"]) == len(PROVIDERS)
                and set(plan) == {"schema", "document_sha256", "lanes", *flags}
                and plan["schema"] == PLAN and plan["document_sha256"] == document_sha256
                and all(plan[k] is v for k, v in flags.items()), "invalid paired review")
    record_flags = flags | {"native_executed": True, "provider_fallback": False,
                            "numerical_equivalence_established": False}
    plan_sha256 = DOC.digest(reviewed)
    DOC.require(type(result.get("lanes")) is dict and set(result["lanes"]) == set(PROVIDERS)
                and set(result) == {"schema", "plan_sha256", "document_sha256", "cases", "lanes", *record_flags}
                and result["schema"] == "simumonde-fictional-provider-study-result-v1"
                and result["plan_sha256"] == plan_sha256 and result["document_sha256"] == document_sha256
                and all(result[k] is v for k, v in record_flags.items()), "invalid paired result")
    audits = {provider: DOC.audit_batch_receipts(lanes[provider], DOC.canonical_batch(lane),
               DOC.canonical_batch(result["lanes"][provider]))
              for provider, lane in zip(PROVIDERS, plan["lanes"], strict=True)}
    first, second = (audits[provider] for provider in PROVIDERS)
    DOC.require(first["installation"] == second["installation"], "paired receipts refer to different kits")
    aligned = align_cases(audits)
    DOC.require(result["cases"] == aligned, "summary does not match the paired lane receipts")
    return {"schema": "simumonde-fictional-provider-study-audit-v1",
            "document_sha256": document_sha256, "plan_sha256": plan_sha256,
            "result_sha256": DOC.digest(recorded), "installation": first["installation"], "cases": aligned,
            "provider_identities": {name: audits[name]["provider_identity"] for name in PROVIDERS},
            "bytes_match_review": True, "executed_by_auditor": False, "authenticity_established": False,
            "clinical_validation": False, "numerical_equivalence_established": False}



def audit_command(argv):
    parser = argparse.ArgumentParser(description="Review two stored simulation lanes without executing a provider.")
    parser.add_argument("document", type=Path)
    parser.add_argument("--plan", type=Path, required=True)
    parser.add_argument("--result", type=Path, required=True)
    for name in ("document", "plan", "result"):
        parser.add_argument(f"--{name}-sha256", required=True)
    args = parser.parse_args(argv)
    try:
        blobs = [DOC.read_pinned_batch_file(getattr(args, name), getattr(args, name + "_sha256"), limit)
                 for name, limit in (("document", DOC.LIMIT), ("plan", 132096), ("result", 557056))]
        result = audit(*blobs)
    except (OSError, ValueError, TypeError, KeyError, RecursionError):
        parser.exit(2, "paired fictional provider audit refused\n")
    sys.stdout.buffer.write(DOC.canonical_batch(result))



def main():
    if sys.argv[1:2] == ["audit"]:
        return audit_command(sys.argv[2:])
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("check", "run"))
    parser.add_argument("document", type=Path)
    for name in ("document-sha256", "kit-sha256", "expect-revision"):
        parser.add_argument("--" + name, required=True)
    parser.add_argument("--kit", required=True, type=Path)
    parser.add_argument("--expect-plan-sha256")
    for p in ("pulse", "biogears"):
        parser.add_argument(f"--{p}-provider-runtime", type=Path)
        parser.add_argument(f"--{p}-provider-runtime-sha256")
    parser.add_argument("--pulse-provider-data", type=Path)
    parser.add_argument("--pulse-provider-data-sha256")
    parser.add_argument("--biogears-libdir", type=Path)
    args = parser.parse_args()
    try:
        needed = (args.expect_plan_sha256, args.pulse_provider_runtime, args.pulse_provider_runtime_sha256,
                  args.pulse_provider_data, args.pulse_provider_data_sha256, args.biogears_provider_runtime,
                  args.biogears_provider_runtime_sha256)
        if args.action == "check":
            DOC.require(not any(x is not None for x in (*needed, args.biogears_libdir)),
                        "check accepts no native operator inputs")
        else:
            DOC.require(all(x is not None for x in needed), "run requires both explicitly pinned providers")
        with args.document.open("rb") as f:
            raw = f.read(DOC.LIMIT + 1)
        DOC.require(DOC.DIGEST.fullmatch(args.document_sha256)
                    and hmac.compare_digest(DOC.digest(raw), args.document_sha256),
                    "wrong document pin")
        lanes = provider_batches(raw)
        plan = review(args, raw, lanes)
        result = plan if args.action == "check" else run(args, raw, lanes, plan)
    except (OSError, ValueError, TypeError, KeyError, RecursionError, subprocess.SubprocessError, zipfile.BadZipFile):
        parser.exit(2, "paired fictional provider study refused\n")
    sys.stdout.buffer.write(DOC.canonical_batch(result))


if __name__ == "__main__":
    main()
