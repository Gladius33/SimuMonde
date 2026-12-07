from contextlib import redirect_stderr, redirect_stdout
import copy
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch
from types import SimpleNamespace
import xml.etree.ElementTree as ET

from gim_author_table import HEADERS,bind,read_tables,rows_for
from gim_sealed_reference import OBSERVERS,POINTS,UNIT
from run_gim_author_profiles import summarize
from run_gim_profile_events import main as events_main


def demo_rows():
    return [list(HEADERS),["Organism","TypeDM",0.0,""]]+[
        ["Organism|Abstract",f"k{i}",float(i),"test-u"] for i in range(1,37)]


def pseudo_model():
    root=ET.Element("Simulation")
    params=ET.SubElement(root,"ParameterList")
    ET.SubElement(params,"P",id="12594",path="GIM_Healthy|Organism|TypeDM",value="2")
    for i in range(1,37):
        ET.SubElement(params,"P",id=str(i),path=f"GIM_Healthy|Organism|Abstract|k{i}",unit="test-u",value=str(i))
    return root


def trace(step):
    x={"times":list(range(POINTS)),"tolerance_reduced":False,
       "observed":{k:{"unit":UNIT,"data":[1.0]+[step]*(POINTS-1)} for k in OBSERVERS}}
    return json.dumps(x).encode()


class GimAuthorProfilesTest(unittest.TestCase):
    def test_workbook_reader_preflight_only_accepts_the_pinned_version(self):
        for version in (None, "2.0.2", "2.0.1"):
            module = SimpleNamespace(__version__=version) if version is not None else None
            out, err = io.StringIO(), io.StringIO()
            args = ["gim", "--workbook-reader-check"]
            with self.subTest(version=version), patch.dict(sys.modules, {"xlrd": module}), \
                    patch.object(sys, "argv", args), redirect_stdout(out), redirect_stderr(err):
                if version == "2.0.1":
                    events_main()
                    self.assertEqual(err.getvalue(), "")
                    self.assertEqual(out.getvalue(),
                        "simumonde-gim-workbook-reader-v1\txlrd\t2.0.1\tno-model-executed\n")
                else:
                    with self.assertRaises(SystemExit) as result:
                        events_main()
                    self.assertEqual(result.exception.code, 2)
                    self.assertEqual(out.getvalue(), "")
                    self.assertEqual(err.getvalue(), "pinned-gim-workbook-reader-unavailable\n")

    def test_reference_table_requires_the_explicit_named_selector_value(self):
        rows=demo_rows()
        valid=rows_for(rows,"Healthy")
        bound=bind(valid,pseudo_model(),"Healthy")
        self.assertEqual(len(bound),37)
        self.assertEqual(bound["12594"],(2.0,0.0))
        for label in ("T1DM","default-guess","file-path"):
            with self.subTest(label=label),self.assertRaises(ValueError):
                rows_for(rows,label)

    def test_ambiguous_path_formula_and_unknown_units_refuse_the_whole_profile(self):
        for fault in ("duplicate","formula","unit","wrong-stock"):
            tree=pseudo_model()
            row=tree.find("ParameterList/P[@id='2']")
            if fault=="duplicate":
                other=copy.deepcopy(row)
                other.set("id","9001")
                tree.find("ParameterList").append(other)
            if fault=="formula": row.set("formulaId","99")
            if fault=="unit": row.set("unit","another")
            if fault=="wrong-stock": tree.find("ParameterList/P[@id='12594']").set("value","0")
            with self.subTest(fault=fault),self.assertRaises(ValueError):
                bind(rows_for(demo_rows(),"Healthy"),tree,"Healthy")

    def test_repeat_identity_units_and_no_implicit_workbook_substitution(self):
        table=demo_rows()
        table[-1]=list(table[-2])
        with self.assertRaises(ValueError):
            rows_for(table,"Healthy")
        with tempfile.TemporaryDirectory() as d:
            bogus=Path(d)/"other.xls"
            bogus.write_bytes(b"not authorized workbook")
            with self.assertRaises(ValueError):
                read_tables(bogus,"Healthy")

    def test_zero_discrepancy_does_not_hide_distinct_profile_evidence(self):
        result=summarize({"stock":trace(2.0),"Healthy":trace(2.0),"T1DM":trace(3.0)})
        self.assertEqual(result["Healthy"]["changed_above_numeric_floor_vs_unclassified_stock"],dict.fromkeys(OBSERVERS,0))
        self.assertEqual(result["T1DM"]["changed_above_numeric_floor_vs_unclassified_stock"],dict.fromkeys(OBSERVERS,300))


if __name__=="__main__":
    unittest.main()
