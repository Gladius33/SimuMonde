"""Private, source-pinned numerical preparation for author GIM scenario 4."""
from dataclasses import replace
from hashlib import sha256
import xml.etree.ElementTree as ET

from gim_author_table import overlay
from gim_protocol_provenance import (
    AUTHOR_OGTT, AUTHOR_SCRIPT_LIMIT, AUTHOR_SCRIPT_PIN, MEAL_EFFECT,
    identify_author_script, inspect_stock, literal,
)
from gim_sealed_reference import PROTOCOL, require, unique
from gim_warm_state import parse, set_literal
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
