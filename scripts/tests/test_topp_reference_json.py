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

    def test_topp_json_declaration_preserves_units_limits_and_unknown_availability(self):
        from types import SimpleNamespace
        from unittest.mock import Mock, patch

        wire = (b"simumonde-topp-reference-declaration-v1\tfictional-metabolic-subsystem-only\t"
                b"topp-source-model-day\tprovider-not-inspected\n"
                b"request\tsimumonde-topp-reference-v1\tlegacy-default-alternatives\n"
                b"request\tsimumonde-topp-reference-v2\tauthored-alternatives\n"
                b"input\tglucose_mg_dl\tmg-per-dl\t1\t1000\tv1-v2\n"
                b"input\tinsulin_uu_ml\tuu-per-ml\t0\t100\tv1-v2\n"
                b"input\tbeta_cell_mass_mg\tmg\t1\t1000\tv1-v2\n"
                b"input\tsensitivity_factor\tdimensionless\t0.1\t1\tv1-v2\n"
                b"input\tproduction_ratio\tdimensionless\t0.6\t1.2\tv2-only\n"
                b"input\tresponse_ratio\tdimensionless\t0.7\t1.8\tv2-only\n"
                b"sample-grid\t3\t16\t365\tstarts-zero-increasing\n"
                b"legacy-defaults\t0.7\t1.6\n"
                b"boundary\tinterior-committed-sample\tapply-after-observation\n"
                b"scope\tnon-clinical\tno-patient-profiles\tno-treatment-doses\n")
        router = Mock()
        router.KIT.canonical.side_effect = lambda value: json.dumps(value).encode()
        router.invoke.return_value = wire
        fixed = SimpleNamespace(kit_sha256="hash", expect_revision="rev")
        package_meta = ({"revision":"rev"}, "runtime", {"executable_sha256":"bin"}, None, "binary")
        with patch.object(CLIENT,"route_module",return_value=router), patch.object(CLIENT,"install_scope",return_value=package_meta):
            result = json.loads(CLIENT.describe(fixed))
            self.assertEqual(result["declaration"]["fields"]["production_ratio"]["minimum"],"0.6")
            self.assertEqual(result["declaration"]["fields"]["insulin_uu_ml"]["unit"],"uu-per-ml")
            self.assertEqual(result["provider_availability"],"unknown")
            self.assertFalse(result["native_executed"])
            self.assertEqual(router.invoke.call_args.args[1:3], (["topp-reference-describe"], None))
            router.runtime_args.assert_not_called()
        for bad in (wire.replace(b"provider-not-inspected",b"provider-available"),
                    wire.replace(b"0.6\t1.2",b"1.2\t0.6"),
                    wire.replace(b"production_ratio",b"drug_amount"),
                    wire + b"extra\n"):
            with self.assertRaises(ValueError):
                CLIENT.read_declaration(bad)

    def test_topp_json_declaration_refuses_document_or_solver_arguments(self):
        from types import SimpleNamespace
        good = dict(action="describe", kit="kit", kit_sha256="hash", expect_revision="rev",
                    document=None, document_sha256=None, wheel=None, wheel_sha256=None,model=None,model_sha256=None)
        CLIENT.check_arguments(SimpleNamespace(**good))
        for bad in (dict(document="scenario"),dict(wheel="solver"),dict(kit=None)):
            with self.assertRaises(ValueError):
                CLIENT.check_arguments(SimpleNamespace(**{**good,**bad}))

    def test_topp_json_solve_never_stages_a_native_provider(self):
        from types import SimpleNamespace
        from unittest.mock import Mock, patch

        raw = json.dumps(request()).encode()
        wire = CLIENT.compile_request(raw)
        fixed = SimpleNamespace(action="solve", kit_sha256="hash")
        package_meta = ({"revision": "rev"}, "runtime", {"executable_sha256": "bin"}, None, "binary")
        preflight = b"simumonde-topp-reference-preflight-v1\tfictional-metabolic-subsystem-only\ttopp-source-model-day\tnot-executed\t7\t3\n"
        local = b"simumonde-topp-local-refinement-v1\tfictional-metabolic-subsystem-only\ttopp-source-model-day\t7\tno-native-provider\ncomplete\t9\n"
        router = Mock()
        router.KIT.canonical.side_effect = lambda value: json.dumps(value).encode()
        with patch.object(CLIENT, "route_module", return_value=router), patch.object(CLIENT, "install_scope", return_value=package_meta):
            router.invoke.side_effect = [preflight, local]
            result = json.loads(CLIENT.dispatch(fixed, raw, wire))
            self.assertEqual(result["schema"], CLIENT.LOCAL_RECEIPT)
            self.assertFalse(result["native_executed"])
            self.assertIsNone(result["provider_identity"])
            self.assertEqual(router.invoke.call_args.args[1:3], (["topp-reference-solve-stdin"], wire))
            router.runtime_args.assert_not_called()
            router.invoke.side_effect = [preflight, local.replace(b"no-native-provider", b"native")]
            with self.assertRaises(ValueError):
                CLIENT.dispatch(fixed, raw, wire)

        args = dict(action="solve", kit="kit", kit_sha256="hash", expect_revision="rev",
                    document_sha256="doc", wheel=None, wheel_sha256=None, model=None, model_sha256=None)
        CLIENT.check_arguments(SimpleNamespace(**args))
        with self.assertRaises(ValueError):
            CLIENT.check_arguments(SimpleNamespace(**{**args, "model": "unexpected"}))
