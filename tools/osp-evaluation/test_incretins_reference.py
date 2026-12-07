import copy
import json
from pathlib import Path
import tempfile
import unittest
import xml.etree.ElementTree as ET

from incretins_reference import PATHS, ROOT, PREFIX, read_source, replace_input, select
from run_incretins_reference import contrast, trace


def doc():
    return {"times": list(range(461)), "tolerance_reduced": False,
            "observed": {k: {"unit":unit,"data":[0.0]*461} for k,(_,unit) in PATHS.items()}}


def encoded(x):
    return json.dumps(x).encode()


class IncretinsReferenceTest(unittest.TestCase):
    def test_exact_native_reference_selects_actual_qualified_observers_only(self):
        tree = ET.Element(ROOT)
        elements = ET.SubElement(tree,"ObserverList")
        for index,(path,unit) in enumerate(PATHS.values(),1):
            node = ET.SubElement(elements,"Observer",id=str(index),path=PREFIX+path,persistable="1")
            if unit is not None:
                node.set("unit",unit)
        self.assertEqual(list(select(tree).values()),[1,2,3,4])
        elements[3].set("path",elements[0].get("path"))
        with self.assertRaises(ValueError):
            select(tree)

    def test_clocks_units_and_model_controls_are_not_interchangeable(self):
        a,b = doc(),doc()
        for row in b["observed"].values():
            row["data"][41:] = [0.125]*420
        self.assertEqual(set(contrast(encoded(a),encoded(b))
                            ["different_samples_above_fixed_numeric_floor"].values()),{420})
        for alter in ("origin","unit","not_finite","wrong_baseline_clock","unjustified_difference_count"):
            bad = copy.deepcopy(b)
            if alter=="origin":
                bad["observed"]["exposure"]["data"][0]=1
            if alter=="unit":
                bad["observed"]["exposure"]["unit"]="wrong"
            if alter=="not_finite":
                bad["observed"]["exposure"]["data"][-1]=float("nan")
            if alter=="wrong_baseline_clock":
                bad["times"][-1]+=1
            if alter=="unjustified_difference_count":
                bad["observed"]["exposure"]["data"][-1]=0
            with self.subTest(alter=alter), self.assertRaises(ValueError):
                contrast(encoded(a),encoded(bad))

    def test_no_tolerance_reduction_or_unpinned_model_is_accepted(self):
        a=doc()
        a["tolerance_reduced"]=True
        with self.assertRaises(ValueError):
            trace(encoded(a))
        with tempfile.TemporaryDirectory() as d:
            archive = Path(d)/"not-the-reference.zip"
            archive.write_bytes(b"not authorized reference")
            with self.assertRaises(ValueError):
                read_source(archive)
        with self.assertRaises(ValueError):
            replace_input(b"<Simulation/>",b"0")


if __name__ == "__main__":
    unittest.main()
