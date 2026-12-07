import json
import unittest

from adult_profile_verify import DATABASE_PIN, Profile
from adult_projection_verify import BASELINE_PIN, REFERENCE_PIN, verify_native


def receipt(run):
    stock = {"reference_sha256": REFERENCE_PIN,"database_sha256": DATABASE_PIN,
             "unit_conversions": 0,"explicit_formulas_written": 0,"disease": False,"treatment_inferred": False,
             "source_values_sha256":"a"*64}
    if not run:
        return {**stock,"schema":"simumonde-known-pkml-adult-projection-preflight-v1",
                "matched_source_parameters":96,"ignored_derived_parameters":53,"parameters_written":0,"models_run":0}
    return {**stock,"schema":"simumonde-known-pkml-adult-projection-run-v1",
            "parameters_written":96,"derived_formula_statuses_retained":53,"models_run":2,
            "time_points":491,"observers":2,"baseline_trace_sha256":BASELINE_PIN,
            "projected_trace_sha256":"b"*64,"changed_sample_counts":[490,488],
            "profile":{"sex":"female","age":55,"height_cm":162,"weight_kg":68,"seed":11221}}


def wire(body):
    return json.dumps(body).encode()+b"\n"


class Projection(unittest.TestCase):
    def test_pksim_projection_preflight_never_claims_to_run_or_change_a_model(self):
        clean = receipt(False)
        self.assertEqual(verify_native(wire(clean),"check"),clean)
        for bad in [{**clean,"models_run":1},{**clean,"parameters_written":96},{**clean,"treatment_inferred":1},
                    {**clean,"matched_source_parameters":95}]:
            with self.assertRaises(ValueError):
                verify_native(wire(bad),"check")
        with self.assertRaises(ValueError):
            verify_native(wire(receipt(True)),"check")

    def test_pksim_projection_rejects_bad_baseline_counts_formula_flags_and_treatment_claims(self):
        clean = receipt(True)
        self.assertEqual(verify_native(wire(clean),"run",Profile("female",55,162,68,11221)),clean)
        for bad in [{**clean,"changed_sample_counts":[0,0]},{**clean,"changed_sample_counts":[492,450]},
                    {**clean,"explicit_formulas_written":1},{**clean,"derived_formula_statuses_retained":52},
                    {**clean,"baseline_trace_sha256":"c"*64},{**clean,"treatment_inferred":True},
                    {**clean,"disease":True},{**clean,"concentration":[1]},
                    {**clean,"profile":{**clean["profile"],"age":56}}]:
            with self.assertRaises(ValueError):
                verify_native(wire(bad),"run",Profile("female",55,162,68,11221))
        duplicated = wire(clean).replace(b'"models_run": 2',b'"models_run": 0, "models_run": 2')
        with self.assertRaises(ValueError):
            verify_native(duplicated,"run",Profile("female",55,162,68,11221))


if __name__ == "__main__":
    unittest.main()
