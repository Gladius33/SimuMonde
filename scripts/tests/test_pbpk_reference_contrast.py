"""A sample-derived contrast for the verified, nonclinical PBPK reference."""

from pathlib import Path
import runpy
import unittest

CHECK = runpy.run_path(str(Path(__file__).resolve().parents[1] / "verify-pbpk-reference-receipt.py"))


class PbpkContrastTests(unittest.TestCase):
    def test_pbpk_contrast_splits_a_zero_crossing_at_its_linear_time(self):
        positive, negative = CHECK["linear_areas"]((3., -1.))
        self.assertEqual((positive, negative), (0.5625, 0.0625))
        self.assertEqual(CHECK["linear_areas"]((-1., 3.)), (positive, negative))
        self.assertEqual(CHECK["linear_areas"]((-0., 0., -0.)), (0., 0.))

    def test_pbpk_contrast_reports_the_earliest_largest_sample_and_preserves_cancellation(self):
        summary = CHECK["solver_contrast"]((1., 1., 1.), (1., 2., 0.))
        self.assertEqual(summary["reference_integral"], 1.)
        self.assertEqual(summary["alternate_integral"], 1.25)
        self.assertEqual(summary["alt_minus_ref_integral"], 0.25)
        self.assertEqual(summary["positive_difference_integral"], 0.375)
        self.assertEqual(summary["negative_difference_integral_magnitude"], 0.125)
        self.assertEqual(summary["largest_absolute_difference_sample"],
                         {"half_model_minute": 1, "alt_minus_ref": 1.})
        inverted = CHECK["solver_contrast"]((1., 2., 0.), (1., 1., 1.))
        self.assertEqual(inverted["alt_minus_ref_integral"], -summary["alt_minus_ref_integral"])
        self.assertEqual(inverted["largest_absolute_difference_sample"],
                         {"half_model_minute": 1, "alt_minus_ref": -1.})

    def test_pbpk_contrast_refuses_preflight_changed_requests_and_hidden_corrupt_channels(self):
        import base64

        kit = CHECK["KIT"]
        model, scope = CHECK["MODEL"], CHECK["SCOPE"]
        req = (b"simumonde-pbpk-reference-pair-v1\nreference-circulation-permille\t940\n"
               b"alternate-circulation-permille\t1060\n")
        receipt = {"schema": "simumonde-p01-published-pbpk-kit-receipt-v1", "scope": scope,
                   "revision": "a" * 40, "kit_sha256": "b" * 64, "runtime_sha256": "c" * 64,
                   "binary_sha256": "d" * 64, "request_sha256": kit["sha"](req),
                   "model_sha256": model, "native_executed": False, "clinical_validation": False,
                   "administration_simulated": False, "includes_vendor_assets": False,
                   "release_authorized": False,
                   "preflight": f"simumonde-pbpk-reference-preflight-v1\t{scope}\t{model}\t940\t1060\tnot-executed"}

        def verified(body, request=req, channel=None, contrast="venous-plasma"):
            raw = kit["canonical"](body)
            return CHECK["verified"](raw, kit["sha"](raw), "b" * 64, "a" * 40,
                                     request, False, channel, contrast)

        with self.assertRaisesRegex(ValueError, "does not record a native run"):
            verified(receipt)
        with self.assertRaisesRegex(ValueError, "choose either"):
            verified(receipt, channel="venous-plasma")

        rows = [f"simumonde-pbpk-reference-native-v1\t2.11.0\t{model}\t{scope}",
                "columns\tprofile\thalf-model-minute\tcvode-4-normalized\trk45-4-normalized"]
        for scale, value in ((940, 0.75), (1060, 0.25)):
            for step in range(41):
                v = 1. if step == 0 else value
                rows.append(f"row\t{scale}\t{step}\t{v}\t0\t0\t0\t{v}\t0\t0\t0")
        rows.append("complete\t82\tno-patient-treatment-or-outcomes")

        def with_rows(lines):
            raw = ("\n".join(lines) + "\n").encode()
            return dict(receipt, native_executed=True, exact_process_repeats=2,
                        result_sha256=kit["sha"](raw), result_base64=base64.b64encode(raw).decode())

        native = with_rows(rows)
        report = verified(native)
        self.assertEqual(report["compared_values"], 328)
        self.assertFalse(report["solver_executed_by_verifier"])
        self.assertFalse(report["authentic_execution_established"])
        view = report["contrast"]
        self.assertEqual(view["profile_permille"], {"reference": 940, "alternate": 1060})
        self.assertEqual(view["solvers"]["cvode"]["alt_minus_ref_integral"], -9.875)
        self.assertEqual(view["solvers"]["cvode"], view["solvers"]["rk45"])
        self.assertEqual(view["maximum_pointwise_solver_difference_gap"], 0.)
        self.assertFalse(view["clinical_inference_supported"])
        batch = verified(native, contrast="all")["contrasts"]
        self.assertEqual(batch["schema"], "simumonde-pbpk-sampled-contrast-set-v1")
        self.assertEqual([x["channel"] for x in batch["channels"]], list(CHECK["CHANNELS"]))
        self.assertEqual(batch["channels"],
                         [verified(native, contrast=channel)["contrast"] for channel in CHECK["CHANNELS"]])
        self.assertEqual(batch["channels"][1]["solvers"]["cvode"]["largest_absolute_difference_sample"],
                         {"half_model_minute": 0, "alt_minus_ref": 0.})
        projection = verified(native, channel="venous-plasma", contrast=None)["projection"]
        self.assertEqual(len(projection["samples"]), 82)

        hidden = rows.copy()
        hidden[3] = hidden[3].removesuffix("\t0") + "\t0.01"
        with self.assertRaisesRegex(ValueError, "numerical comparison differs"):
            verified(with_rows(hidden))
        with self.assertRaisesRegex(ValueError, "required nonclinical scope and identity"):
            verified(native, req.replace(b"1060", b"1070"))
