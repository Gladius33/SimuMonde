"""Private, source-pinned numerical preparation for author GIM scenario 4."""
from dataclasses import replace
from hashlib import sha256
import xml.etree.ElementTree as ET

from gim_author_table import overlay
from gim_meal_rebase import _set_token
from gim_protocol_provenance import (
    AUTHOR_OGTT, AUTHOR_SCRIPT_LIMIT, AUTHOR_SCRIPT_PIN, MEAL_EFFECT,
    identify_author_script, inspect_stock, literal,
)
from gim_sealed_reference import PROTOCOL, require, unique
from gim_warm_state import Plan, parse, seed, set_literal
from private_osp_runtime import verified_file

SETTLING_END = 1000
SCENARIO_END = 350
SENSITIVITY = "GIM_Healthy|Organism|S_I"


def _parameters(raw):
    return unique(ET.fromstring(raw).findall("{*}ParameterList/{*}P"))


def _control(raw):
    params = _parameters(raw)
    active_flags = {k: p for k, p in params.items()
                    if p.get("path", "").endswith("|ProtocolSchemaItem|Active")}
    require(len(active_flags) == 17 and "28245" in active_flags)
    for k, p in active_flags.items():
        literal(params, k, p.get("path"), "", "0")
    literal(params, "14927", MEAL_EFFECT + "Active", "", "0")
    literal(params, "786", SENSITIVITY, "", "1")


def _horizon(raw, until):
    require(until in (SETTLING_END, SCENARIO_END))
    root = ET.fromstring(raw)
    for name, old, new in (("StartTime", 0, 0), ("EndTime", 300, until),
                            ("NumberOfTimePoints", 301, until + 1)):
        require([node.text for node in root.findall(".//{*}" + name)] == [str(old)])
        a, b = (f"<{name}>{n}</{name}>".encode("ascii") for n in (old, new))
        require(raw.count(a) == 1)
        raw = raw.replace(a, b)
    return raw


def _mark_for_capture(_, tag):
    require(tag.count(b'persistable="0"') == 1)
    return tag.replace(b'persistable="0"', b'persistable="1"')


def prepare(model, table, author_script):
    stock, _ = inspect_stock(model)
    require(identify_author_script(author_script) == AUTHOR_OGTT)
    with verified_file(author_script, AUTHOR_SCRIPT_LIMIT, AUTHOR_SCRIPT_PIN) as handle:
        raw = handle.read(AUTHOR_SCRIPT_LIMIT + 1)
    require(len(raw) <= AUTHOR_SCRIPT_LIMIT and sha256(raw).hexdigest() == AUTHOR_SCRIPT_PIN)
    source = raw.decode("utf-8-sig")
    for line in ("initExact = 1;", "initSimTime = 1000;", "        simTime = 350;",
                 "    setSimulationTime(0 : initSimTime, 1);", "    setSimulationTime(0 : simTime, 1);",
                 "                setParameter(1,'*|Organism|S_I',1);"):
        require(line in source.splitlines())
    base = parse(stock)
    authored, detail = overlay(stock, table, "Healthy")
    _control(authored)
    # The workbook modifies only parameters; verify the exact variable list, too.
    stock_variables = ET.fromstring(stock).find("{*}VariableList")
    profile_variables = ET.fromstring(authored).find("{*}VariableList")
    require(stock_variables is not None and profile_variables is not None
            and ET.tostring(stock_variables) == ET.tostring(profile_variables))
    plan = replace(base, source=authored)
    before = _horizon(set_literal(authored, plan.literal, _mark_for_capture), SETTLING_END)
    _control(before)
    return plan, before, detail


def _scenario_fields():
    # Order of operations in the pinned numerical example; not a patient
    # input, clinical dose calculator, or an instruction to administer anything.
    amount_per_model_mass = 100 / 73 * 1e-3
    energy = 100 * 3.87
    energy = energy * 1e3 / 0.239
    energy = energy * 100 * 60 * 60
    return (
        ("28254", PROTOCOL + "DosePerBodyWeight", "kg/kg", "0.001125", repr(amount_per_model_mass)),
        ("28244", PROTOCOL + "Start time", "min", "0", "0"),
        ("28245", PROTOCOL + "Active", "", "0", "1"),
        ("14926", MEAL_EFFECT + "Meal|Start time", "min", "60000", "0"),
        ("14915", MEAL_EFFECT + "Meal energy content", "kg*dm²/min²", "451872000000", repr(energy)),
        ("14918", MEAL_EFFECT + "Meal fraction solid", "", "0", "0"),
        ("14922", MEAL_EFFECT + "Meal volume", "l", "0.1", "0.25"),
        ("14927", MEAL_EFFECT + "Active", "", "0", "1"),
    )


def followup(plan, final_values):
    require(type(plan) is Plan)
    _control(plan.source)
    result = seed(plan, final_values)
    untouched = _parameters(plan.source)
    for k, path, unit, old, new in _scenario_fields():
        literal(untouched, k, path, unit, old)
        if old != new:
            result = _set_token(result, k, path, old, new)
    applied = _parameters(result)
    require(set(applied) == set(untouched))
    for k, path, unit, old, new in _scenario_fields():
        literal(applied, k, path, unit, new)
        untouched[k].set("value", new)
    require(all(p.attrib == applied[k].attrib for k, p in untouched.items()))
    return _horizon(result, SCENARIO_END)


def paired_followup(plan, final_values):
    """Fork the same model clock and literal frontier without changing other inputs."""
    authored = followup(plan, final_values)
    control = authored
    enabled = {"28245": PROTOCOL + "Active", "14927": MEAL_EFFECT + "Active"}
    for k, path in enabled.items():
        control = _set_token(control, k, path, "1", "0")
    checks = _parameters(control)
    for k, path in enabled.items():
        literal(checks, k, path, "", "0")
    # Prove the fork is invertible byte for byte. All literal and formula
    # states, numeric inputs, clocks, and solver declarations stay identical.
    restore = control
    for k, path in enabled.items():
        restore = _set_token(restore, k, path, "0", "1")
    require(restore == authored and control != authored)
    return control, authored
