"""Bounded fictional input and candidate selection, without any native engine."""

from pathlib import Path
import runpy
import unittest

CHECK = runpy.run_path(str(Path(__file__).resolve().parents[1] / "compare-pbpk-reference-target.py"))
HEADER = (b"simumonde-pbpk-synthetic-target-v1\nscope\tfictional-numerical-reference-only\n"
          b"maximum-error-ppm\t1000\nchannel\thalf-model-minute\tnormalized-ratio\n")
TARGET = HEADER + b"venous-plasma\t1\t0.5\narterial-plasma\t18\t1.25e-2\n"


class PbpkFictionalTargetTests(unittest.TestCase):
    def test_pbpk_target_canonical_grid_does_not_accept_patient_records_or_aliases(self):
        scale, observations = CHECK["parse_target"](TARGET)
        self.assertEqual(scale, 1000)
        self.assertEqual(observations, [("venous-plasma", 1, .5), ("arterial-plasma", 18, .0125)])
        for raw in (TARGET.replace(b"fictional-numerical-reference-only", b"clinical"),
                    TARGET.replace(b"\t18\t", b"\t41\t"), TARGET.replace(b"0.5", b"NaN"),
                    TARGET.replace(b"0.5", b"-0"), TARGET.replace(b"0.5", b"0.5,"),
                    TARGET + b"arterial-plasma\t18\t0.1\n",
                    TARGET.replace(b"venous-plasma\t1", b"venous-plasma\t0").replace(b"\t18\t", b"\t0\t"),
                    TARGET.replace(b"1000", b"1000001", 1), TARGET + b"name\t1\t0.1\n"):
            with self.subTest(raw=raw[-100:]), self.assertRaises(ValueError):
                CHECK["parse_target"](raw)

    def test_pbpk_target_only_selects_a_unique_two_solver_match_within_the_grid(self):
        limit, obs = CHECK["parse_target"](TARGET)

        def rows(cv_error, rk_error):
            return {(channel, step): (target + cv_error, target + rk_error)
                    for channel, step, target in obs}

        candidates = {940: rows(0, 0), 960: rows(.01, .01), 1060: rows(.01, .01), 1100: rows(.01, .01)}
        report = CHECK["evaluate"](limit, obs, candidates)
        self.assertEqual(report["outcome"], "unique-within-supplied-grid")
        self.assertEqual(report["selected_abstract_profile_permille"], 940)
        self.assertFalse(report["clinical_inference_supported"])
        candidates[960] = rows(0, .01)
        report = CHECK["evaluate"](limit, obs, candidates)
        self.assertEqual(report["outcome"], "solver-sensitive-within-grid")
        self.assertIsNone(report["selected_abstract_profile_permille"])
        candidates[960] = rows(0, 0)
        self.assertEqual(CHECK["evaluate"](limit, obs, candidates)["outcome"], "ambiguous-within-grid")
        for key in candidates:
            candidates[key] = rows(.01, .01)
        self.assertEqual(CHECK["evaluate"](limit, obs, candidates)["outcome"], "no-match-within-grid")
