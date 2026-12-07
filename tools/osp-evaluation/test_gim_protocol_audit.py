"""No third-party source files or observations are needed for portable tests."""
from dataclasses import replace
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
import xml.etree.ElementTree as ET

from gim_protocol_provenance import AUTHOR_OGTT, BORGHI, STOCK, compare, identify_author_script, literal


class ProtocolAudit(unittest.TestCase):
    def test_matched_metadata_is_not_permission_to_compare_trajectories(self):
        same = compare(STOCK, STOCK)
        self.assertTrue(same["protocol_metadata_match"])
        self.assertFalse(same["permission_to_compare_trajectories"])
        a = compare(STOCK, AUTHOR_OGTT)
        self.assertEqual(a["incompatibilities"], ["oral_stimulus_basis:mismatch",
                         "gastric_meal_effect_active:mismatch", "timeline:mismatch"])
        self.assertFalse(a["protocol_metadata_match"])

    def test_unknown_gastric_state_and_blood_matrix_cannot_silently_become_plasma(self):
        a = compare(STOCK, BORGHI)
        self.assertIn("gastric_meal_effect_active:unknown", a["incompatibilities"])
        self.assertIn("glucose:matrix-mismatch", a["incompatibilities"])
        self.assertFalse(a["permission_to_compare_trajectories"])
        with self.assertRaises(ValueError):
            compare(STOCK, replace(STOCK, observations=STOCK.observations + (("glucose", "plasma"),)))

    def test_tampered_source_and_ambiguous_literal_are_refused(self):
        with TemporaryDirectory() as d:
            p = Path(d) / "script.m"
            p.write_text("invented protocol\n")
            with self.assertRaises(ValueError):
                identify_author_script(p)
        original = ET.Element("P", {"path": "exact", "unit": "min", "value": "0"})
        literal({"11": original}, "11", "exact", "min", "0")
        with self.assertRaises(ValueError):
            literal({"11": original, "12": original}, "11", "exact", "min", "0")
        original.set("formulaId", "7")
        with self.assertRaises(ValueError):
            literal({"11": original}, "11", "exact", "min", "0")


if __name__ == "__main__":
    unittest.main()
