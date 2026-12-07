"""Audit protocol identity without deriving a dose or interpreting trajectories."""
import xml.etree.ElementTree as ET

from gim_sealed_reference import PROTOCOL, SIZE, SOURCE_PIN, require, unique, verify_document
from private_osp_runtime import verified_file

MEAL_EFFECT = "GIM_Healthy|Events|Meal Effect_1|"


def literal(params, ident, path, unit, value):
    p = params[ident]
    require(p.get("path") == path and (p.get("unit") or "") == unit
            and p.get("value") == value and not any("formula" in k.lower() for k in p.attrib))
    require(sum(q.get("path") == path for q in params.values()) == 1)


def inspect_fields(raw, active):
    require(type(active) is bool)
    root = ET.fromstring(raw)
    params = unique(root.findall("{*}ParameterList/{*}P"))
    literal(params, "28245", PROTOCOL + "Active", "", "1" if active else "0")
    literal(params, "28244", PROTOCOL + "Start time", "min", "0")
    literal(params, "28254", PROTOCOL + "DosePerBodyWeight", "kg/kg", "0.001125")
    literal(params, "28256", PROTOCOL + "Volume of water/body weight", "l/kg", "0.001125")
    literal(params, "14927", MEAL_EFFECT + "Active", "", "0")
    literal(params, "14926", MEAL_EFFECT + "Meal|Start time", "min", "60000")
    drug_mass = params["28252"]
    require(drug_mass.get("formulaId") == "28255" and drug_mass.get("path") == PROTOCOL + "Dose"
            and drug_mass.get("unit") == "kg" and drug_mass.get("value") is None)
    formulas = unique(root.findall("{*}FormulaList/*"))
    f = formulas["28255"]
    refs = unique(f.findall("{*}ReferenceList/*"), "alias")
    require(f.findtext("{*}Equation") == "DosePerBodyWeight * BW"
            and {k: v.get("id") for k, v in refs.items()} == {"DosePerBodyWeight": "28254", "BW": "3"})
    require(params["3"].get("path") == "GIM_Healthy|Organism|Weight"
            and params["3"].get("unit") == "kg" and params["3"].get("formulaId") == "23")
    return {"stock_oral_event_active": active, "gastric_meal_effect_active": False,
            "oral_stimulus_basis": "body-mass-relative-stock-literal",
            "timeline": "xml-clock-zero-no-authored-steady-state",
            "observations": {"glucose": "plasma", "insulin": "plasma", "glucagon": "plasma"},
            "mass_inferred": False}


def inspect_stock(path):
    with verified_file(path, SIZE, SOURCE_PIN) as f:
        raw = f.read(SIZE + 1)
    verify_document(raw, False)
    return raw, inspect_fields(raw, False)
