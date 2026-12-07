import copy
from pathlib import Path
import tempfile
import unittest
import xml.etree.ElementTree as ET

from audit_incretins_protocol import evaluate, mismatches, paper_cases
from incretins_protocol_inventory import APPLICATIONS, Event, PARAM, inventory
from incretins_reference import ROOT, read_source


def example():
    root = ET.Element(ROOT)
    params = ET.SubElement(root,"ParameterList")
    rules = ET.SubElement(root,"FormulaList")
    events = ET.SubElement(root,"EventList")

    def param(path,value,unit=None):
        identifier = str(len(params)+1)
        p = ET.SubElement(params,"P",path=path,id=identifier,value=str(value))
        if unit is not None:
            p.set("unit",unit)
        return identifier

    def event(expr, refs):
        identifier = str(100+len(rules))
        rule = ET.SubElement(rules,"ExplicitFormula",id=identifier)
        ET.SubElement(rule,"Equation").text = expr
        references = ET.SubElement(rule,"ReferenceList")
        for a,b in refs.items():
            ET.SubElement(references,"Reference",alias=a,id=b)
        ET.SubElement(events,"Event",conditionFormulaId=identifier)

    for name,value in APPLICATIONS.items():
        path = PARAM + value
        target = path+"Application_1|ProtocolSchemaItem|"
        start = 40 if name=="oral-reference" else 80 if name.startswith("infuse-") else 100
        refs = {"StartTime":param(target+"Start time",start,"min"),"Time":"0"}
        if name=="oral-reference":
            event("Time=StartTime",refs)
            continue
        refs["Active"] = param(path+"Active",int(name.startswith("infuse-")))
        event("Active AND Time>=StartTime",refs)
        if name.startswith("infuse-"):
            refs["InfusionTime"] = param(target+"Infusion time",360,"min")
            event("Active AND Time>=StartTime+InfusionTime",refs)
    return root


class IncretinsProtocolInventoryTest(unittest.TestCase):
    def test_event_clock_uses_active_condition_and_exact_reference_anchor(self):
        raw = ET.tostring(example())
        anchor, events, disabled = inventory(raw)
        self.assertEqual(anchor,40)
        self.assertEqual(events,(Event("infuse-glp1",40,360),Event("infuse-gip",40,360)))
        self.assertEqual(disabled,("bolus-glp1","bolus-gip"))

    def test_protocol_graph_refuses_unbound_timer_formula_and_unit_substitution(self):
        root=example()
        for case in ("redirect","unit","formula","disabled-not-binary"):
            clone=copy.deepcopy(root)
            if case=="redirect":
                clone.find("{*}FormulaList/*/{*}ReferenceList/*").set("id","999")
            elif case=="unit":
                clone.find("{*}ParameterList/*").set("unit","s")
            elif case=="formula":
                clone.find("{*}ParameterList/*").set("formulaId","102")
            else:
                p=next(x for x in clone.findall("{*}ParameterList/*") if x.get("path").endswith("|Active"))
                p.set("value","2")
            with self.subTest(case=case),self.assertRaises(ValueError):
                inventory(ET.tostring(clone))

    def test_mismatch_refuses_quantitative_use_and_identifies_clock_version(self):
        result=evaluate(ET.tostring(example()))
        for panel in result["author_figure_comparisons"].values():
            self.assertEqual(panel["protocol_alignment"],"mismatch")
            self.assertEqual({x["reason"] for x in panel["reasons"]},
                             {"start-mismatch","additional-active-event"})
        self.assertFalse(result["numeric_fitting_or_comparison_performed"])
        self.assertFalse(result["associated_study"]["independent_external_validation"])
        singleton = (Event("infuse-glp1",20,360),)
        self.assertEqual(paper_cases(singleton)["figure-6a"]["protocol_alignment"],"timing-only-match")
        self.assertEqual(mismatches(singleton,singleton),[])

    def test_archive_cannot_be_substituted_and_event_identity_cannot_repeat(self):
        with tempfile.TemporaryDirectory() as d:
            fake = Path(d)/"other.zip"
            fake.write_bytes(b"not authorized archive")
            with self.assertRaises(ValueError):
                read_source(fake)
        repeated=(Event("infuse-glp1",20,360),)*2
        with self.assertRaises(ValueError):
            mismatches(repeated,())


if __name__ == "__main__":
    unittest.main()
