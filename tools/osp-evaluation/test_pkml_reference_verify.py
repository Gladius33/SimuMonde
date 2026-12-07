"""Portable checks: no upstream model, runtime, native library, test result or network."""
import json
from pathlib import Path
import tempfile
import unittest
import xml.etree.ElementTree as ET

import pkml_reference_verify as reference
from private_osp_runtime import verified_file


class Endpoint(unittest.TestCase):
    def setUp(self):
        self.root = tempfile.TemporaryDirectory()
        self.addCleanup(self.root.cleanup)
        self.model = Path(self.root.name) / "model.xml"
        self.data = Path(self.root.name) / "test.json"

    def test_pkml_reference_grid_and_observers_reject_wrong_shapes_and_nonfinite_data(self):
        times = [float(i * 2) for i in range(reference.POINTS - 1)] + [1440]
        clean = {"minutes": times, "values": [[0] * reference.POINTS, [2] * reference.POINTS]}
        self.data.write_text(json.dumps(clean))
        self.assertEqual(reference.managed_result(self.data), (times, clean["values"]))
        for bad in [
            {**clean, "source": "patient"},
            {**clean, "minutes": times[:20] + [10] + times[21:]},
            {**clean, "minutes": times[:-1] + [0]},
            {**clean, "values": [[0] * reference.POINTS]},
            {**clean, "values": [[float("inf")] * reference.POINTS, clean["values"][1]]},
            {**clean, "values": [[True] * reference.POINTS, clean["values"][1]]},
        ]:
            with self.subTest(case=list(bad)):
                self.data.write_text(json.dumps(bad))
                with self.assertRaises(ValueError):
                    reference.managed_result(self.data)

    def test_pkml_reference_requires_exact_export_role_for_both_selected_paths(self):
        xml = '<Simulation xmlns="http://www.systems-biology.com"><ObserverList>'
        for counter, path in enumerate(reference.PATHS, start=1):
            xml += f'<Observer id="{counter}" path="Placeholder|{path}" persistable="1"/>'
        xml += '</ObserverList></Simulation>'
        self.model.write_text(xml)
        self.assertEqual(reference.selected_observers(self.model), [1, 2])
        for bad in [
            xml.replace("persistable=\"1\"", "persistable=\"0\"", 1),
            xml.replace('id="2"', 'id="1"'),
            xml.replace('id="2"', 'id="200001"'),
            xml.replace('Placeholder|', "Wrong|Unexpected|"),
            xml.replace("<ObserverList>", "<Wrong>").replace("</ObserverList>", "</Wrong>"),
            "<SimulationTransfer/>",
        ]:
            with self.subTest(case=bad[:70]):
                self.model.write_text(bad)
                with self.assertRaises((ValueError, ET.ParseError)):
                    reference.selected_observers(self.model)

    def test_pkml_reference_operator_pin_refuses_unrelated_or_oversized_input(self):
        self.model.write_bytes(bytes(range(128)))
        with self.assertRaises(ValueError):
            with verified_file(self.model, 128, "0" * 64):
                self.fail("unmatched open")
        with self.assertRaises(ValueError):
            with verified_file(self.model, 127, "0" * 64):
                self.fail("oversized open")


if __name__ == "__main__":
    unittest.main()
