"""No third-party source files or observations are needed for portable tests."""
from dataclasses import replace
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
import xml.etree.ElementTree as ET

from gim_protocol_provenance import AUTHOR_OGTT, BORGHI, STOCK, bind_author_readouts, compare, identify_author_script, literal, readout_contract


class ProtocolAudit(unittest.TestCase):
    def test_matched_metadata_is_not_permission_to_compare_trajectories(self):
        same = compare(STOCK, STOCK)
        self.assertTrue(same["protocol_metadata_match"])
        self.assertFalse(same["permission_to_compare_trajectories"])
        a = compare(STOCK, AUTHOR_OGTT)
        self.assertEqual(a["incompatibilities"], ["oral_stimulus_basis:mismatch",
                         "gastric_meal_effect_active:mismatch", "timeline:mismatch", "glucagon:matrix-unknown"])
        self.assertFalse(a["protocol_metadata_match"])

    def test_unknown_gastric_state_and_blood_matrix_cannot_silently_become_plasma(self):
        a = compare(STOCK, BORGHI)
        self.assertIn("gastric_meal_effect_active:unknown", a["incompatibilities"])
        self.assertIn("glucose:matrix-mismatch", a["incompatibilities"])
        self.assertFalse(a["permission_to_compare_trajectories"])
        with self.assertRaises(ValueError):
            compare(STOCK, replace(STOCK, observations=STOCK.observations + (("glucose", "plasma"),)))

    def test_matching_matrices_do_not_override_unknown_or_different_sampling_sites(self):
        arterial = replace(STOCK, sampling_sites=(("glucose", "arterial"),))
        result = compare(STOCK, arterial)
        self.assertIn("glucose:sampling-site-mismatch", result["incompatibilities"])
        self.assertIn("insulin:sampling-site-unknown", result["incompatibilities"])
        self.assertFalse(result["protocol_metadata_match"])
        self.assertFalse(result["permission_to_compare_trajectories"])
        unknown = compare(STOCK, BORGHI)
        self.assertIn("glucose:matrix-mismatch", unknown["incompatibilities"])
        self.assertIn("glucose:sampling-site-unknown", unknown["incompatibilities"])
        with self.assertRaises(ValueError):
            compare(STOCK, replace(STOCK, sampling_sites=(("oxygen", "peripheral-venous"),)))
        with self.assertRaises(ValueError):
            compare(STOCK, replace(STOCK, sampling_sites=(("glucose", "arterial"), ("glucose", "venous"))))

    def test_author_readouts_are_not_the_full_stock_catalog(self):
        fixture = ("    if success\n"
                   "        [simtime, sim_values_G] = getSimulationResult('*|Organism|PeripheralVenousBlood|Glucose|Plasma', 1);\n"
                   "        [~, sim_values_I] = getSimulationResult('*|Organism|PeripheralVenousBlood|Insulin|Plasma', 1);\n"
                   "        switch m\n")
        bind_author_readouts(fixture)
        with self.assertRaises(ValueError):
            bind_author_readouts(fixture.replace("|Glucose|", "|Glucagon|"))
        with self.assertRaises(ValueError):
            bind_author_readouts(fixture.replace("|PeripheralVenousBlood|", "|ArterialBlood|"))
        with self.assertRaises(ValueError):
            bind_author_readouts(fixture * 2)

    def test_readout_contract_keeps_absence_distinct_from_unknown_sampling_site(self):
        declared = readout_contract(AUTHOR_OGTT)
        self.assertEqual(set(declared), {"glucose", "insulin"})
        self.assertEqual(declared["glucose"], {"matrix": "plasma", "sampling_site": "peripheral-venous"})
        self.assertEqual(readout_contract(BORGHI)["glucose"],
                         {"matrix": "blood-unspecified-matrix", "sampling_site": None})
        self.assertIn("glucagon", readout_contract(STOCK))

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
