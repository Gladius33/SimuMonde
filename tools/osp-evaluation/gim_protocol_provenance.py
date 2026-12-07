"""Audit protocol identity without deriving a dose or interpreting trajectories."""
from dataclasses import dataclass
from pathlib import Path
import re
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


AUTHOR_SCRIPT_PIN = "6cd652d8d2c23bceb5ed715625e614edc66fb0d46065c74c058a5e8560f0c2f0"
AUTHOR_SOURCE_REVISION = "17a7f8eaac8d6c3e3f49d0a6e0fe6101e4bc3e18"
AUTHOR_SCRIPT_LIMIT = 40_000


@dataclass(frozen=True)
class Protocol:
    oral_stimulus_basis: str
    gastric_meal_effect_active: bool | None
    timeline: str
    observations: tuple[tuple[str, str], ...]
    sampling_sites: tuple[tuple[str, str], ...] = ()


PERIPHERAL_VENOUS = "peripheral-venous"
STOCK = Protocol("body-mass-relative-stock-literal", False, "xml-clock-zero-no-authored-steady-state",
                 (("glucose", "plasma"), ("insulin", "plasma"), ("glucagon", "plasma")),
                 tuple((label, PERIPHERAL_VENOUS) for label in ("glucose", "insulin", "glucagon")))
AUTHOR_OGTT_PATHS = {
    "sim_values_G": "Organism|PeripheralVenousBlood|Glucose|Plasma",
    "sim_values_I": "Organism|PeripheralVenousBlood|Insulin|Plasma",
}
AUTHOR_OGTT = Protocol("fixed-absolute-script-overrides-per-mass", True, "author-steady-state-then-event",
                       (("glucose", "plasma"), ("insulin", "plasma")),
                       tuple((label, PERIPHERAL_VENOUS) for label in ("glucose", "insulin")))
BORGHI = Protocol("fixed-absolute-study-load", None, "published-oral-study-protocol",
                   (("glucose", "blood-unspecified-matrix"), ("insulin", "plasma"), ("glucagon", "plasma")))


def bind_author_readouts(text):
    blocks = re.findall(r"(?ms)^    if success[ \t]*\n(.*?)(?=^        switch m[ \t]*$)", text)
    require(len(blocks) == 1)
    applications = re.findall(
        r"(?m)^        \[(?:simtime|~), (sim_values_[A-Z])\] = "
        r"getSimulationResult\('\*\|([^']+)', 1\);[ \t]*$", blocks[0],
    )
    require(len(applications) == len(AUTHOR_OGTT_PATHS) and dict(applications) == AUTHOR_OGTT_PATHS)


def identify_author_script(path: Path):
    with verified_file(path, AUTHOR_SCRIPT_LIMIT, AUTHOR_SCRIPT_PIN) as f:
        text = f.read(AUTHOR_SCRIPT_LIMIT + 1).decode("utf-8-sig")
    branches = re.findall(r"(?m)^    case 4\s*\n(.*?)(?=^    case 5\s*$)", text, re.S)
    # The script may use case 4 in more than one function. Bind the input
    # setter by name, never infer intervention identity from the XML filename.
    input_setter = text.split("\nfunction setInputs(", 1)[1].split("\nfunction ", 1)[0]
    matches = [b for b in branches if b in input_setter]
    require(len(matches) == 1)
    branch = matches[0]
    for needle in ("100 / bw * 1e-3", "DosePerBodyWeight", "Meal Effect_1|Meal energy content",
                   "Meal Effect_1|Meal volume", "setParameter(1,'*|Events|Meal Effect_1|Active'"):
        require(needle in branch)
    require("setSSInputs(weight, m);" in text and "setInputs(weight, m);" in text
            and text.index("setSSInputs(weight, m);") < text.index("setInputs(weight, m);"))
    bind_author_readouts(text)
    return AUTHOR_OGTT


def readout_contract(protocol):
    require(type(protocol) is Protocol)
    sites = dict(protocol.sampling_sites)
    return {name: {"matrix": matrix, "sampling_site": sites.get(name)}
            for name, matrix in protocol.observations}


def compare(reference, candidate):
    require(type(reference) is Protocol and type(candidate) is Protocol)
    reasons = []
    for key in ("oral_stimulus_basis", "gastric_meal_effect_active", "timeline"):
        actual = getattr(candidate, key)
        if actual is None:
            reasons.append(key + ":unknown")
        elif getattr(reference, key) != actual:
            reasons.append(key + ":mismatch")
    a, b = dict(reference.observations), dict(candidate.observations)
    require(len(a) == len(reference.observations) and len(b) == len(candidate.observations))
    ref_sites, candidate_sites = dict(reference.sampling_sites), dict(candidate.sampling_sites)
    require(len(ref_sites) == len(reference.sampling_sites) and len(candidate_sites) == len(candidate.sampling_sites)
            and set(ref_sites) <= set(a) and set(candidate_sites) <= set(b))
    for label, unit in a.items():
        if label not in b:
            reasons.append(label + ":matrix-unknown")
        else:
            if unit != b[label]:
                reasons.append(label + ":matrix-mismatch")
            if label in ref_sites:
                if label not in candidate_sites:
                    reasons.append(label + ":sampling-site-unknown")
                elif ref_sites[label] != candidate_sites[label]:
                    reasons.append(label + ":sampling-site-mismatch")
    return {"protocol_metadata_match": not reasons, "incompatibilities": reasons,
            "permission_to_compare_trajectories": False}
