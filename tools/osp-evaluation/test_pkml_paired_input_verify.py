import copy
import json
import unittest

from adult_profile_verify import DATABASE_PIN, Profile
from adult_projection_verify import BASELINE_PIN, REFERENCE_PIN
from pkml_paired_input_verify import scales, verify_paired, wire

PROFILE = Profile("male", 38, 172, 71, 31)
RECEIPT = {
    "schema": "simumonde-known-pkml-paired-input-run-v1",
    "reference_sha256": REFERENCE_PIN, "database_sha256": DATABASE_PIN,
    "fraction_a_permille": 0, "fraction_b_permille": 500,
    "parameters_written_a": 96, "parameters_written_b": 96,
    "derived_formula_statuses_retained_each": 53, "explicit_formulas_written": 0,
    "unit_conversions": 0, "fixed_protocol_time": True, "models_run": 3,
    "time_points": 491, "observers": 2, "baseline_trace_sha256": BASELINE_PIN,
    "zero_a": True, "zero_b": False, "disease": False, "treatment_inferred": False,
    "trace_a_sha256": "a"*64, "trace_b_sha256": "b"*64, "source_values_sha256": "c"*64,
    "profile": {"sex":"male","age":38,"height_cm":172,"weight_kg":71,"seed":31},
    "comparisons": [{"a_less":490,"a_more":0}, {"a_less":487,"a_more":0}],
}


def encoded(d):
    return json.dumps(d).encode("ascii") + b"\n"


class PairedInputVerifyTest(unittest.TestCase):
    def test_exact_paired_native_receipt(self):
        checked = verify_paired(encoded(RECEIPT), PROFILE, (0,500))
        self.assertEqual(checked, RECEIPT)
        body = wire(checked)
        self.assertIn("inputs\t0\t500\n", body)
        self.assertIn("compare\t491\t2\t490\t0\t487\t0\n", body)
        self.assertIn("zero\ttrue\tfalse\n", body)
        self.assertNotIn("concentration", body)

    def test_distinct_scales_must_be_canonical(self):
        self.assertEqual(scales(("0","1000")), (0,1000))
        for bad in [("00","500"),("-1","50"),("0","0"),("1001","0"),("1.0","0"),
                    ("0 ","500"),("٣","500"),(False,"500"),("500",)]:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                scales(bad)

    def test_receipt_is_bound_to_profile_and_both_ordered_controls(self):
        for profile,fractions in [(Profile("male",39,172,71,31),(0,500)),
                                  (PROFILE,(500,0)),(PROFILE,(0,400)),(PROFILE,(False,500))]:
            with self.subTest(profile=profile, fractions=fractions), self.assertRaises(ValueError):
                verify_paired(encoded(RECEIPT), profile, fractions)

    def test_receipt_rejects_output_values_aliases_and_modified_protocol(self):
        alternatives = [{"concentration_values":[0,1]}, {"fixed_protocol_time":False},
                        {"trace_b_sha256":RECEIPT["trace_a_sha256"]},
                        {"baseline_trace_sha256":"d"*64}, {"treatment_inferred":True},
                        {"comparisons":[{"a_less":490,"a_more":1}]*2},
                        {"comparisons":[{"a_less":492,"a_more":0}]*2},
                        {"comparisons":[{"a_less":0,"a_more":0}]*2}]
        for change in alternatives:
            with self.subTest(change=change), self.assertRaises(ValueError):
                verify_paired(encoded({**copy.deepcopy(RECEIPT),**change}), PROFILE, (0,500))


if __name__ == "__main__":
    unittest.main()
