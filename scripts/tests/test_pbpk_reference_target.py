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

    def test_pbpk_target_binds_receipts_requests_target_and_four_unique_candidates(self):
        import base64

        compare = CHECK["compare"]
        kit = CHECK["KIT"]
        model, scope = CHECK["RECEIPT"]["MODEL"], CHECK["SCOPE"]
        kp, rev = "b" * 64, "a" * 40

        def make(a, b, values, runtime="c" * 64):
            request = (f"simumonde-pbpk-reference-pair-v1\nreference-circulation-permille\t{a}\n"
                       f"alternate-circulation-permille\t{b}\n").encode()
            rows = [f"simumonde-pbpk-reference-native-v1\t2.11.0\t{model}\t{scope}",
                    "columns\tprofile\thalf-model-minute\tcvode-4-normalized\trk45-4-normalized"]
            for profile, (ve, ar) in zip((a, b), values, strict=True):
                for step in range(41):
                    channels = f"{ve}\t{ar}\t0\t0" if step else "1\t0\t0\t0"
                    rows.append(f"row\t{profile}\t{step}\t{channels}\t{channels}")
            raw = ("\n".join(rows + ["complete\t82\tno-patient-treatment-or-outcomes"]) + "\n").encode()
            wrapper = kit["canonical"]({"schema": "simumonde-p01-published-pbpk-kit-receipt-v1", "scope": scope,
                                        "revision": rev, "kit_sha256": kp, "runtime_sha256": runtime,
                                        "binary_sha256": "d" * 64, "request_sha256": kit["sha"](request),
                                        "model_sha256": model, "native_executed": True,
                                        "clinical_validation": False, "administration_simulated": False,
                                        "includes_vendor_assets": False, "release_authorized": False,
                                        "preflight": f"simumonde-pbpk-reference-preflight-v1\t{scope}\t{model}\t{a}\t{b}\tnot-executed",
                                        "result_sha256": kit["sha"](raw), "exact_process_repeats": 2,
                                        "result_base64": base64.b64encode(raw).decode()})
            return wrapper, kit["sha"](wrapper), request

        first = make(940,1060,((.5,.0125),(.6,.02)))
        second = make(915,1130,((.3,.01),(.65,.04)))
        proof = compare(TARGET, kit["sha"](TARGET), [first, second], kp, rev)
        self.assertEqual(proof["selected_abstract_profile_permille"], 940)
        self.assertEqual(proof, compare(TARGET, kit["sha"](TARGET), [second, first], kp, rev))
        self.assertFalse(proof["solver_executed_by_comparison"])
        self.assertFalse(proof["authentic_execution_established"])
        self.assertEqual(len(proof["candidates"]), 4)
        for sources in ([first], [first, first], [first, make(915,1130,((.3,.01),(.65,.04)), "f"*64)],
                        [(first[0], "1"*64, first[2]), second],
                        [(first[0], first[1], first[2].replace(b"940", b"950")), second]):
            with self.subTest(count=len(sources)), self.assertRaises(ValueError):
                compare(TARGET, kit["sha"](TARGET), sources, kp, rev)
        with self.assertRaisesRegex(ValueError, "target digest mismatch"):
            compare(TARGET, "1"*64, [first, second], kp, rev)

    def test_pbpk_target_json_api_has_the_same_observation_contract_without_extra_fields(self):
        import json

        data = {"schema": CHECK["JSON_FORMAT"], "scope": CHECK["SCOPE"], "maximum_error_ppm": 1000,
                "observations": [{"channel": "venous-plasma", "half_model_minute": 1, "normalized_ratio": "0.5"},
                                 {"channel": "arterial-plasma", "half_model_minute": 18, "normalized_ratio": "1.25e-2"}]}
        canonical = json.dumps(data).encode()
        self.assertEqual(CHECK["parse_api_target"](canonical), CHECK["parse_target"](TARGET))
        for raw in (canonical.replace(b'"0.5"', b'0.5'),
                    canonical.replace(b'"maximum_error_ppm": 1000', b'"maximum_error_ppm": true'),
                    canonical.replace(b'"scope":', b'"scope": "clinical", "scope":', 1),
                    canonical.replace(b'"channel":', b'"patient_id": "unwanted", "channel":', 1),
                    canonical.replace(b'"0.5"', b'"0.5\\t0"')):
            with self.subTest(raw=raw[-100:]), self.assertRaises(ValueError):
                CHECK["parse_api_target"](raw)
