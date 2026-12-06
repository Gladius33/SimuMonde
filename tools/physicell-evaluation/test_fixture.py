"""Portable bounded-format tests; no native solve, vendor model, or clinical data."""
import copy
import struct
import unittest

from fixture_runtime import CONFIG_SHA,DATES,REVISION,SCOPE,SEED,fixed_settings
from sample_observations import mat_columns,validate_xml
from verify_fixture import SCHEMA,canonical,verify


class TissueFixture(unittest.TestCase):
    def test_tissue_fixture_accepts_only_the_expected_numeric_matrix_shape(self):
        blob=struct.pack("<5i",0,2,2,0,5)+b"cells"+struct.pack("<4d",1.,2.,3.,4.)
        self.assertEqual(list(mat_columns(blob,"cells",2,2,2)),[(1.,2.),(3.,4.)])
        for bad in (blob[:-1],blob+b"x",blob.replace(b"cells",b"other"),
                    struct.pack("<i",1)+blob[4:]):
            with self.assertRaises(ValueError):
                list(mat_columns(bad,"cells",2,2,2))
        with self.assertRaises(ValueError):
            fixed_settings(b"<PhysiCell_settings/>")

    def test_tissue_fixture_ignores_volatile_metadata_but_refuses_unknown_output_references(self):
        xml=b'''<MultiCellDS version="2" type="snapshot/simulation"><metadata><software>
        <name>PhysiCell</name><version>1.14.2</version></software><current_time units="min">60</current_time>
        <created>ignored</created></metadata><filename>output00000001_microenvironment0.mat</filename>
        <simplified_data source="PhysiCell"><labels><label index="0" size="1">ID</label>
        <label index="1" size="3">position</label><label index="4" size="1">total_volume</label>
        <label index="5" size="1">cell_type</label><label index="26" size="1">dead</label>
        </labels><filename>output00000001_cells.mat</filename></simplified_data></MultiCellDS>'''
        validate_xml(xml,"output00000001",60)
        validate_xml(xml.replace(b"ignored",b"also ignored"),"output00000001",60)
        for bad in (xml.replace(b"output00000001_cells.mat",b"elsewhere.mat"),
                    xml.replace(b'index="26"',b'index="25"'),
                    xml.replace(b'units="min"',b'units="seconds"')):
            with self.assertRaises(ValueError):
                validate_xml(bad,"output00000001",60)

    def test_tissue_receipt_preserves_snapshot_identities_and_refuses_clinical_scope(self):
        rows=[{"elapsed_simulation_minutes":t,"total_agents":2,"dead_agents":0,"live_agents":2,"mesh_columns":10000,
               "native_oxygen_scalar_min":10.,"native_oxygen_scalar_max":20.,
               "oxygen_scalar_unit":"fixture-native-no-medical-interpretation",
               "cell_matrix_sha256":"a"*64,"field_matrix_sha256":"b"*64} for t in DATES]
        body=dict(schema=SCHEMA,scope=SCOPE,revision=REVISION,source_xml_sha256=CONFIG_SHA,
                  prepared_xml_sha256="e"*64,binary_sha256="c"*64,seed=SEED,threads=1,observations=rows)
        self.assertEqual(verify(canonical(body))["observations"],rows)
        for invalid in (
            lambda v:v.update(scope="patient-prognosis"),
            lambda v:v["observations"][1].update(dead_agents=3),
            lambda v:v["observations"][1].update(elapsed_simulation_minutes=120),
            lambda v:v["observations"][1].update(oxygen_scalar_unit="patient oxygenation"),
        ):
            wrong=copy.deepcopy(body)
            invalid(wrong)
            with self.assertRaises(ValueError):
                verify(canonical(wrong))


if __name__=="__main__":
    unittest.main()
