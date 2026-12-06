import importlib.util
import json
from pathlib import Path
import unittest

PATH = Path(__file__).resolve().parents[1] / "topp-reference-json.py"
spec = importlib.util.spec_from_file_location("topp_reference_json", PATH)
CLIENT = importlib.util.module_from_spec(spec)
spec.loader.exec_module(CLIENT)


def request():
    return {"schema": CLIENT.SCHEMA, "clock": CLIENT.CLOCK,
            "synthetic_initial": {"glucose_mg_dl": "250", "insulin_uu_ml": "2.8", "beta_cell_mass_mg": "37"},
            "sensitivity_factor": "0.45", "compare_after": 7, "sample_model_day": [0, 7, 30]}


class ToppJsonTests(unittest.TestCase):
    def test_topp_json_source_day_compiles_to_the_exact_rust_request(self):
        raw = json.dumps(request()).encode()
        expected = (b"simumonde-topp-reference-v1\nclock\ttopp-source-model-day\n"
                    b"synthetic-initial\t250\t2.8\t37\nsensitivity-factor\t0.45\n"
                    b"compare-after\t7\nsample-model-day\t0\nsample-model-day\t7\nsample-model-day\t30\n")
        self.assertEqual(CLIENT.compile_request(raw), expected)
        self.assertEqual(CLIENT.compile_request(json.dumps(request(), sort_keys=True).encode()), expected)

    def test_topp_json_refuses_hours_doses_patient_fields_or_ambiguous_numbers(self):
        raw = json.dumps(request()).encode()
        for bad in (raw.replace(b"topp-source-model-day", b"hours"),
                    raw.replace(b"synthetic_initial", b"patient_profile"),
                    raw.replace(b"sensitivity_factor", b"drug_dose"),
                    raw.replace(b'"0.45"', b"0.45"),
                    raw.replace(b'"0.45"', b'"0.45e0"'),
                    raw.replace(b'"0.45"', b"NaN"),
                    raw.replace(b"0, 7, 30", b"0, 7, 7"),
                    raw.replace(b"0, 7, 30", b"0, 7, true"),
                    raw.replace(b'"compare_after": 7', b'"compare_after": 30'),
                    raw.replace(b'"compare_after": 7', b'"compare_after": 7, "compare_after": 7')):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                CLIENT.compile_request(bad)

    def test_topp_json_does_not_allow_implicit_solver_start_or_unpinned_model(self):
        from types import SimpleNamespace

        base = dict(kit="kit", kit_sha256="hash", expect_revision="rev", document_sha256="doc",
                    wheel=None, wheel_sha256=None, model=None, model_sha256=None)
        CLIENT.check_arguments(SimpleNamespace(action="check", **base))
        for overrides in (dict(action="compile"), dict(action="check", wheel="wheel"),
                          dict(action="check", document_sha256=None), dict(action="run"),
                          dict(action="run", wheel="wheel", wheel_sha256="digest",
                               model="model", model_sha256="arbitrary")):
            with self.subTest(overrides=overrides), self.assertRaises(ValueError):
                CLIENT.check_arguments(SimpleNamespace(**{**base, **overrides}))

    def test_topp_json_preflight_binds_output_without_touching_a_wheel_or_model(self):
        from types import SimpleNamespace
        from unittest.mock import Mock, patch

        raw = json.dumps(request()).encode()
        wire = CLIENT.compile_request(raw)
        kit = Mock()
        kit.ARCHIVE = "runtime.tar"
        kit.check_kit.return_value = ({"revision": "rev", "members": {"runtime.tar": {"sha256": "archive"}}}, {})
        kit.canonical.side_effect = lambda value: json.dumps(value).encode()
        installer = Mock()
        installer.VERIFY.verified_archive.return_value = ({"executable_sha256": "bin"}, {})
        installer.PACKAGE.PROGRAM = "binary"
        router = Mock(KIT=kit, INSTALL=installer)
        router.invoke.return_value = (b"simumonde-topp-reference-preflight-v1\tfictional-metabolic-subsystem-only"
                                      b"\ttopp-source-model-day\tnot-executed\t7\t3\n")
        args = SimpleNamespace(action="check", kit="kit", kit_sha256="hash", expect_revision="rev")
        with patch.object(CLIENT, "route_module", return_value=router):
            result = json.loads(CLIENT.dispatch(args, raw, wire))
            self.assertEqual(result["compiled_request_sha256"], CLIENT.sha(wire))
            self.assertEqual(result["document_sha256"], CLIENT.sha(raw))
            self.assertFalse(result["native_executed"])
            self.assertFalse(result["clinical_validation"])
            self.assertIsNone(result["provider_identity"])
            self.assertEqual(router.invoke.call_args.args[1:3], (["topp-reference-check-stdin"], wire))
            router.runtime_args.assert_not_called()
            kit.read_regular.assert_not_called()
            router.invoke.return_value = router.invoke.return_value.replace(b"\t7", b"\t8")
            with self.assertRaises(ValueError):
                CLIENT.dispatch(args, raw, wire)

    def test_topp_json_v2_compiles_explicit_alternatives_and_preserves_old_contract(self):
        v1 = request()
        v2 = {**v1, "schema": CLIENT.AUTHORED_SCHEMA, "production_ratio": "0.88", "response_ratio": "1.22"}
        a, b = [CLIENT.compile_request(json.dumps(x).encode()) for x in (v1,v2)]
        self.assertIn(b"production-ratio\t0.88\nresponse-ratio\t1.22\n", b)
        self.assertNotIn(b"production-ratio", a)
        for bad in ({**v2, "response_ratio": "1.81"}, {**v2, "production_ratio": 0.88},
                    {**v1, "production_ratio": "0.88", "response_ratio": "1.22"}):
            with self.assertRaises(ValueError):
                CLIENT.compile_request(json.dumps(bad).encode())
