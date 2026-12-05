"""Synthetic receipt corruption tests; native reproductions are exercised separately."""
import importlib.util
from pathlib import Path
import unittest

from receipt_traces import EXPOSURE_UNITS, SHUNT_UNITS

spec = importlib.util.spec_from_file_location("study", Path(__file__).with_name("p01-study.py"))
study = importlib.util.module_from_spec(spec)
spec.loader.exec_module(study)

GRID = (0, 1000, 2000, 3000)


def request(model, params):
    return (b"simumonde-fictional-experiment-v1\nprofile\tfemale\t43\t1.68\t65\nmodel\t"
            + model + b"\n" + b"".join(b"parameter\t" + key + b"\t" + value + b"\n"
                                      for key, value in params)
            + b"".join(f"sample-ms\t{t}\n".encode() for t in GRID))


def trace(header, columns, label, reference, trial):
    lead = header + b"\ncolumns\t" + columns + b"\n"
    return lead + b"".join(b"observation\t" + arm + f"\t{t}\t{500+i}\t".encode() + values + b"\n"
                           for arm, rows in ((b"reference", reference), (label, trial))
                           for i, (t, values) in enumerate(zip(GRID, rows)))


class PairedReceipt(unittest.TestCase):
    def assert_shape(self, req, valid, bad_pairs):
        self.assertEqual(study.result_body(valid, req), valid)
        for bad_request, bad_result in bad_pairs:
            with self.subTest(request=bad_request, result=bad_result):
                with self.assertRaises(ValueError):
                    study.result_body(bad_result, bad_request)

    def test_thermal_receipt_requires_complete_matched_grid_units_and_ambient_window(self):
        req = request(b"ambient-temperature-course-v1", (
            (b"onset-ms", b"1000"), (b"return-ms", b"2000"), (b"ambient-delta-degc", b"-3")))
        columns = b"ambient-temperature:degC\tcore-temperature:degC\tskin-temperature:degC\tconvective-heat-loss:W"
        h = b"simumonde-api-ambient-course-v1\tpulse-4.4.0\t5e29e5b\t1000\t2000\t-3\t20\trestored-ambient-only\tclinical-use-unsupported"
        baseline = [b"22\t37\t32\t20"] * 4
        valid = trace(h, columns, b"ambient-stimulus", baseline,
                      [*baseline[:2], b"19\t37\t31\t30", b"22\t37\t31\t-2"])
        self.assert_shape(req, valid, (
            (req, valid.replace(b"heat-loss:W", b"heat-loss:J")),
            (req, valid.replace(b"stimulus\t2000", b"stimulus\t1000")),
            (req, valid.replace(b"stimulus\t1000\t501\t22", b"stimulus\t1000\t501\t23")),
            (req, valid.replace(b"\t-2\n", b"\tNaN\n")),
            (req, b"\n".join(valid.split(b"\n")[:-2]) + b"\n"),
            (req.replace(b"-3", b"-2"), valid),
            (req.replace(b"-3", b"-8"), valid.replace(b"\t-3\t", b"\t-8\t")),
        ))

    def test_shunt_receipt_keeps_gas_units_separate_and_binds_the_model_coefficient(self):
        req = request(b"pulmonary-shunt-window-v1", (
            (b"onset-ms", b"1000"), (b"withdrawal-ms", b"2000"), (b"model-coefficient", b"0.38")))
        columns = b"\t".join(SHUNT_UNITS)
        h = (b"simumonde-api-shunt-course-v1\tpulse-4.4.0\t5e29e5b\t1000\t2000\t0.38\t20"
             b"\tmodel-coefficient-not-shunt-fraction\tclinical-use-unsupported")
        baseline = [b"0.98\t99\t41\t42\t5"] * 4
        valid = trace(h, columns, b"shunt-event", baseline,
                      [*baseline[:2], b"0.90\t62\t40\t43\t6", b"0.97\t97\t41\t42\t5.1"])
        self.assert_shape(req, valid, (
            (req, valid.replace(b"model-coefficient-not-shunt-fraction", b"measured-shunt-fraction")),
            (req, valid.replace(b"venous-oxygen-partial-pressure:mmHg", b"oxygen-saturation:fraction")),
            (req, valid.replace(b"shunt-event\t2000\t502", b"shunt-event\t2000\t501")),
            (req.replace(b"withdrawal-ms\t2000", b"withdrawal-ms\t3000"), valid),
            (req.replace(b"0.38", b"0.39"), valid),
        ))

    def test_exposure_receipt_distinguishes_unavailable_compartments_and_refuses_dose_fields(self):
        req = request(b"inhaled-exposure-study-v1", ((b"fixture-ms", b"1000"),))
        columns = b"\t".join((*EXPOSURE_UNITS, b"missing=-"))
        header = (b"simumonde-api-inhaled-exposure-v1\tpulse-4.4.0\t5e29e5b\tAlbuterol\t1000\t20"
                  b"\tsample-before-fixture\tno-dosing-input\tclinical-use-unsupported")
        baseline = [b"0\t-\t-"] * 4
        valid = trace(header, columns, b"fixture", baseline,
                      [*baseline[:2], b"0.1\t1\t2", b"0.2\t2\t3"])
        self.assert_shape(req, valid, (
            (req, valid.replace(b"fixture\t1000\t501\t0\t-\t-", b"fixture\t1000\t501\t0\t0\t-")),
            (req, valid.replace(b"mass-in-tissue:ug", b"mass-in-tissue:mg")),
            (req, valid.replace(b"\t2\t3\n", b"\t2\t-3\n")),
            (req, valid.replace(b"no-dosing-input", b"dose-enabled")),
            (req.replace(b"sample-ms\t0", b"parameter\tdose\t1\nsample-ms\t0"), valid),
        ))


if __name__ == "__main__":
    unittest.main()
