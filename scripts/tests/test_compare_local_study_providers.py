"""Provider-pair local contract; native runs require separately pinned operators."""
import importlib.util
import subprocess
import sys
import tempfile
from pathlib import Path
from types import SimpleNamespace
import unittest
from unittest.mock import patch

SCRIPT = Path(__file__).resolve().parents[1] / "compare-local-study-providers.py"
SPEC = importlib.util.spec_from_file_location("paired_study", SCRIPT)
STUDY = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(STUDY)
DOC = STUDY.DOC


def fixture():
    profile = {"sex_model": "female", "age_years": "43", "height_m": "1.68", "mass_kg": "65"}
    return {"schema": STUDY.SCHEMA, "cases": [
        {"label": "juniper", "experiment": {"profile": profile, "model": "shared-exercise-v1",
         "parameters": {"onset-ms": "1000", "withdrawal-ms": "3000", "exercise-level": "0.1"},
         "sample_ms": [0, 1000, 2000, 3000, 4000]}},
        {"label": "sage", "experiment": {"profile": profile | {"age_years": "52"},
         "model": "quiet-respiratory-grid-v1", "parameters": {}, "sample_ms": [0, 20, 2000],
         "posture": "unspecified"}},
    ]}


class ProviderStudy(unittest.TestCase):
    def test_paired_routes_bind_the_exact_same_fictional_case_to_each_provider(self):
        raw = DOC.canonical_batch(fixture())
        lanes = STUDY.provider_batches(raw)
        workflows = [DOC.batch_jobs(lane) for lane in lanes.values()]
        self.assertEqual(list(lanes), list(STUDY.PROVIDERS))
        for a, b in zip(workflows[0][1], workflows[1][1], strict=True):
            self.assertTrue(a[2].startswith(b"simumonde-fictional-study-router-v1\nengine\tpulse-4.4.0\n"))
            self.assertEqual(a[2].split(b"\n\n")[1], b[2].split(b"\n\n")[1])
        for extra in ({"engine": "pulse-4.4.0"}, {"model": "sleep-treatment"}, {"patient_name": "sample"}):
            changed = fixture()
            changed["cases"][1]["experiment"].update(extra)
            with self.assertRaises(ValueError):
                STUDY.provider_batches(DOC.canonical_batch(changed))

    def test_paired_review_requires_both_routes_and_refuses_unreviewed_native_run(self):
        args = SimpleNamespace(kit="/dev/null", kit_sha256="1"*64, expect_revision="a"*40,
                               expect_plan_sha256="b"*64)
        raw = DOC.canonical_batch(fixture())
        lanes = STUDY.provider_batches(raw)
        def preflight(_, lane):
            engine, jobs = DOC.batch_jobs(lane)
            return {"engine": engine, "installation": {"revision": "a"*40}, "native_executed": False,
                    "cases": [{"route": job[3]} for job in jobs]}
        with patch.object(DOC, "preflight_batch", side_effect=preflight) as f, \
             patch.object(STUDY, "check_operators") as provider:
            plan = STUDY.review(args, raw, lanes)
            self.assertEqual(f.call_count, 2)
            self.assertFalse(plan["native_executed"])
            with self.assertRaises(ValueError):
                STUDY.run(args, raw, lanes, plan)
            provider.assert_not_called()
        def bad(_, lane):
            p = preflight(_, lane)
            if p["engine"].startswith("biogears"):
                p["cases"].reverse()
            return p
        with patch.object(DOC, "preflight_batch", side_effect=bad):
            with self.assertRaises(ValueError):
                STUDY.review(args, raw, lanes)

    def test_paired_audit_rederives_ordered_bindings_and_refuses_a_rehashed_summary(self):
        raw = DOC.canonical_batch(fixture())
        flags = {"state_coupling": False, "clinical_validation": False, "delivery_authorized": False}
        installed = {"revision": "a"*40, **{k: "b"*64 for k in DOC.BATCH_INSTALLATION[1:]}}
        plan = dict(flags, schema=STUDY.PLAN, native_executed=False, document_sha256=DOC.digest(raw), lanes=[])
        receipts, summary = {}, {}
        for provider, lane in STUDY.provider_batches(raw).items():
            _, jobs = DOC.batch_jobs(lane)
            base = dict(flags, engine=provider, installation=installed, document_sha256=DOC.digest(lane))
            cases, observations = [], []
            for label, body, request, model in jobs:
                route = "fictional-example"
                wire = f"simumonde-fictional-study-route-v1\t{provider}\t{route}\tnative-result\tno-fallback-no-coupling\nfictional\t{label}\n"
                pin = DOC.digest(wire.encode("ascii"))
                common = dict(label=label, model=model, route=route, input_sha256=DOC.digest(body),
                              request_sha256=DOC.digest(request))
                cases.append(common | {"preflight_output_sha256": "c"*64})
                identity = {"scope": "entrypoint-and-explicit-assets-not-transitive-runtime",
                            "entrypoint_sha256": "d"*64}
                if provider == STUDY.PROVIDERS[0]:
                    identity["technical_asset_manifest_sha256"] = "e"*64
                receipt = dict(installed | flags, schema="simumonde-local-study-kit-receipt-v2",
                               selected_engine=provider, native_executed=True, provider_identity=identity,
                               includes_vendor_assets=False, rendered_output=wire, output_sha256=pin,
                               request_sha256=common["request_sha256"])
                observations.append(common | {"receipt": receipt})
                row = summary.setdefault(label, dict(label=label, model=model, route=route, output_sha256={}))
                row["output_sha256"][provider] = pin
            plan_lane = dict(base, schema=DOC.BATCH_PLAN, native_executed=False, cases=cases)
            plan["lanes"].append(plan_lane)
            receipts[provider] = dict(base, schema="simumonde-fictional-experiment-batch-result-v1",
                                      native_executed=True, review_sha256=DOC.digest(DOC.canonical_batch(plan_lane)),
                                      cases=observations)
        reviewed = DOC.canonical_batch(plan)
        result = dict(flags, schema="simumonde-fictional-provider-study-result-v1", native_executed=True,
                      provider_fallback=False, numerical_equivalence_established=False,
                      document_sha256=DOC.digest(raw), plan_sha256=DOC.digest(reviewed),
                      lanes=receipts, cases=list(summary.values()))
        with patch.object(DOC, "load_router", side_effect=AssertionError("runtime loaded")):
            audit = STUDY.audit(raw, reviewed, DOC.canonical_batch(result))
            self.assertTrue(audit["bytes_match_review"])
            self.assertFalse(audit["authenticity_established"])
            self.assertEqual(audit["cases"], list(summary.values()))
            changed = result | {"cases": result["cases"][::-1]}
            with self.assertRaisesRegex(ValueError, "summary does not match"):
                STUDY.audit(raw, reviewed, DOC.canonical_batch(changed))
            swapped = result | {"lanes": dict(zip(receipts, reversed(tuple(receipts.values())), strict=True))}
            with self.assertRaises(ValueError):
                STUDY.audit(raw, reviewed, DOC.canonical_batch(swapped))

    def test_paired_audit_cli_requires_pinned_inputs_and_does_not_accept_provider_options(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            data = [DOC.canonical_batch(fixture()), b"{}\n", b"{}\n"]
            paths = [folder / name for name in ("document", "plan", "result")]
            for path, body in zip(paths, data, strict=True):
                path.write_bytes(body)
            args = [sys.executable, "-B", SCRIPT, "audit", paths[0], "--plan", paths[1], "--result", paths[2],
                    "--document-sha256", DOC.digest(data[0]), "--plan-sha256", DOC.digest(data[1]),
                    "--result-sha256", DOC.digest(data[2])]
            for extra in ([], ["--pulse-provider-runtime", str(folder / "bad")]):
                denied = subprocess.run(args + extra, capture_output=True, timeout=10)
                self.assertEqual((denied.returncode, denied.stdout), (2, b""))
            with patch.object(DOC, "load_router", side_effect=AssertionError("runtime loaded")), \
                 patch.object(DOC, "execute_batch", side_effect=AssertionError("runtime launched")):
                with self.assertRaisesRegex(ValueError, "invalid paired review"):
                    STUDY.audit(*data)

    def test_paired_readout_preserves_native_units_and_refuses_a_rehashed_wrong_clock(self):
        import json
        spec = importlib.util.spec_from_file_location("paired_readout", SCRIPT.with_name("read-paired-study-observations.py"))
        readout = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(readout)
        raw = DOC.canonical_batch(fixture())
        revisions = dict(zip(STUDY.PROVIDERS, ("5e29e5b", "4195c28b"), strict=True))
        units = "sample_ms\tnative_s\trate_per_min\ttidal_ml\tnative_derived_ventilation_l_per_min"
        lanes = {}
        for provider in STUDY.PROVIDERS:
            identity = ("simumonde-api-quiet-respiratory-grid-v1", provider, revisions[provider],
                        "posture-unspecified", "instantaneous-modeled-values", "clinical-use-unsupported")
            head = "\t".join(("simumonde-fictional-study-route-v1", provider, "fixture",
                             "native-result", "no-fallback-no-coupling"))
            clock = 10 if provider == STUDY.PROVIDERS[0] else 20
            body = [head, "\t".join(identity), units,
                    f"0\t{clock}\t10\t500\t5", f"20\t{clock}.02\t10.0\t500\t5",
                    f"2000\t{clock+2}\t10\t500\t5", "complete\t2000"]
            lanes[provider] = {"cases": [{"label": "sage", "receipt": {"rendered_output": "\n".join(body)+"\n"}}]}
        record = {"lanes": lanes}
        def structural_audit(_, __, received):
            value = json.loads(received)
            pins = {k: DOC.digest(v["cases"][0]["receipt"]["rendered_output"].encode("ascii"))
                    for k, v in value["lanes"].items()}
            return {"document_sha256": DOC.digest(raw), "plan_sha256": "0"*64,
                    "result_sha256": DOC.digest(received), "cases":
                    [{"label": "sage", "model": "quiet-respiratory-grid-v1", "output_sha256": pins}]}
        with patch.object(readout.PAIR, "audit", side_effect=structural_audit):
            report = readout.project(raw, b"", DOC.canonical_batch(record), "sage")
            pulse, bg = (report["lanes"][p] for p in STUDY.PROVIDERS)
            self.assertEqual(pulse["units"]["derived_ventilation"], "L/min")
            self.assertEqual(pulse["series"]["observed"][1]["respiratory_rate"], "10.0")
            self.assertEqual([x["series"]["observed"][0]["native_s"] for x in (pulse,bg)], ["10","20"])
            self.assertFalse(report["computed_cross_provider_effect"])
            with self.assertRaises(ValueError):
                readout.project(raw, b"", DOC.canonical_batch(record), "unknown")
            row = record["lanes"][STUDY.PROVIDERS[0]]["cases"][0]["receipt"]
            row["rendered_output"] = row["rendered_output"].replace("10.02", "10.04")
            with self.assertRaisesRegex(ValueError, "provider clock"):
                readout.project(raw, b"", DOC.canonical_batch(record), "sage")

    def test_paired_all_case_readout_keeps_checked_differences_within_each_provider(self):
        import json
        spec = importlib.util.spec_from_file_location("paired_readout", SCRIPT.with_name("read-paired-study-observations.py"))
        readout = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(readout)
        raw = DOC.canonical_batch(fixture())
        revisions = ("5e29e5b", "4195c28b")
        lanes = {}
        for provider, revision, level, origin in zip(STUDY.PROVIDERS, revisions, (1, 2), (10, 20), strict=True):
            head = "\t".join(("simumonde-fictional-study-route-v1", provider, "fixture",
                             "native-result", "no-fallback-no-coupling"))
            grid = (0, 1000, 2000, 3000, 4000)
            exercise = [head, "\t".join(("simumonde-api-exercise-model-course-v1", provider, revision,
                        "1000", "3000", "0.1", "20", "5", "boundary-observed-before-control",
                        "clinical-use-unsupported")), "comparison\twithin-provider-reference\tno-model-state-sharing"]
            response = lambda time: level if time > 1000 else 0
            exercise.extend(f"model-difference\t{time}\t{response(time):.2f}\t0\t0" for time in grid)
            for arm in ("reference", "exercise"):
                exercise.extend(f"observation\t{arm}\t{time}\t{origin + time//1000}\t"
                                f"{70 + (response(time) if arm == 'exercise' else 0)}\t10\t90" for time in grid)
            quiet = [head, "\t".join(("simumonde-api-quiet-respiratory-grid-v1", provider, revision,
                        "posture-unspecified", "instantaneous-modeled-values", "clinical-use-unsupported")),
                     "sample_ms\tnative_s\trate_per_min\ttidal_ml\tnative_derived_ventilation_l_per_min",
                     f"0\t{origin}\t10\t500\t5", f"20\t{origin}.02\t10\t500\t5",
                     f"2000\t{origin+2}\t10\t500\t5", "complete\t2000"]
            lanes[provider] = {"cases": [
                {"label": label, "receipt": {"rendered_output": "\n".join(lines)+"\n"}}
                for label, lines in (("juniper", exercise), ("sage", quiet))
            ]}
        record = {"lanes": lanes}
        def structural_audit(_, __, received):
            value = json.loads(received)
            return {"document_sha256": DOC.digest(raw), "plan_sha256": "0"*64,
                    "result_sha256": DOC.digest(received), "cases": [
                {"label": label, "model": model, "output_sha256": {
                    provider: DOC.digest(value["lanes"][provider]["cases"][index]["receipt"]["rendered_output"].encode("ascii"))
                    for provider in STUDY.PROVIDERS}}
                for index, (label, model) in enumerate(
                    (("juniper", "shared-exercise-v1"), ("sage", "quiet-respiratory-grid-v1")))]}
        render = lambda: readout.project_all(raw, b"", DOC.canonical_batch(record),
                                             include_within_provider_differences=True)
        with patch.object(readout.PAIR, "audit", side_effect=structural_audit) as audit:
            report = render()
            self.assertEqual(audit.call_count, 1)
            self.assertEqual([x["label"] for x in report["cases"]], ["juniper", "sage"])
            exercise, quiet = report["cases"]
            self.assertFalse(report["computed_cross_provider_effect"])
            self.assertFalse(report["clinical_validation"])
            for provider, expected in zip(STUDY.PROVIDERS, ("1.00", "2.00"), strict=True):
                contrast = exercise["lanes"][provider]["series"]["exercise_minus_reference"]
                self.assertEqual([r["sample_ms"] for r in contrast], list(grid))
                self.assertEqual([r["heart_rate"] for r in contrast], ["0.00", "0.00", expected, expected, expected])
                self.assertNotIn("exercise_minus_reference", quiet["lanes"][provider]["series"])
            with self.assertRaisesRegex(ValueError, "requires two exercise arms"):
                readout.project(raw, b"", DOC.canonical_batch(record), "sage",
                                include_within_provider_differences=True)
            row = record["lanes"][STUDY.PROVIDERS[1]]["cases"][0]["receipt"]
            row["rendered_output"] = row["rendered_output"].replace(
                "model-difference\t2000\t2.00", "model-difference\t2000\t9.00")
            with self.assertRaisesRegex(ValueError, "does not match the two separate observations"):
                render()


if __name__ == "__main__":
    unittest.main()
