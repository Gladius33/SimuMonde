import json
from pathlib import Path
import tempfile
import unittest

from gim_sealed_reference import OBSERVERS, POINTS, UNIT, archive_variant, verify_document
from run_gim_meal_reference import compare, open_trace


def data(post=2):
    return {"times":list(range(POINTS)),"tolerance_reduced":False,
            "observed":{k:{"unit":UNIT,"data":[1]+[post]*(POINTS-1)} for k in OBSERVERS}}


def encode(x):
    return json.dumps(x).encode()


class GimMealReferenceTest(unittest.TestCase):
    def test_requires_shared_origin_and_detects_all_three_model_outputs(self):
        y=compare(encode(data()),encode(data(3)))
        self.assertEqual(y["grid_points"],301)
        self.assertTrue(y["matched_initial_observations"])
        self.assertEqual(y["changed_above_numeric_floor"],dict.fromkeys(OBSERVERS,300))

    def test_refuses_partial_or_changed_initial_observations(self):
        for reason in ("initial","zero","no-effect","nan"):
            a,b=data(),data(3)
            row=b["observed"]["glucose"]["data"]
            if reason=="initial": row[0]=2
            if reason=="zero": b["observed"]["glucose"]["data"]=[0]*POINTS
            if reason=="no-effect": b["observed"]["glucose"]["data"]=a["observed"]["glucose"]["data"]
            if reason=="nan": row[-1]=float("nan")
            with self.subTest(reason=reason),self.assertRaises(ValueError):
                compare(encode(a),encode(b))

    def test_rejects_another_model_grid_or_measurement_unit(self):
        for mutation in ("axis","reduced-tolerance","different-unit"):
            x=data()
            if mutation=="axis": x["times"][50]=49.5
            if mutation=="reduced-tolerance": x["tolerance_reduced"]=True
            if mutation=="different-unit": x["observed"]["insulin"]["unit"]="mg/L"
            with self.subTest(mutation=mutation),self.assertRaises(ValueError):
                open_trace(encode(x))
        with tempfile.TemporaryDirectory() as d:
            fake=Path(d)/"not-the-reference.xml"
            fake.write_bytes(b"<Simulation/>")
            with self.assertRaises(ValueError):
                archive_variant(fake)
        with self.assertRaises(ValueError):
            verify_document(b"<Simulation/>",True)


if __name__=="__main__":
    unittest.main()
