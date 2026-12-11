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


if __name__ == "__main__":
    unittest.main()
