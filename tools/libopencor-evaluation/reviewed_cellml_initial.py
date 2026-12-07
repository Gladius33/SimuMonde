"""Plan strictly reviewable time-zero changes, without running native code."""
from decimal import Decimal
import re
import xml.etree.ElementTree as ET

import audit_local_cellml_bundle as audit

PROFILE = "simumonde-cellml-reviewed-initial-series-profile-v1"
SCHEMA = "simumonde-cellml-reviewed-initial-series-request-v1"
RESULT = "simumonde-cellml-reviewed-initial-series-result-v1"
NS = "{http://www.cellml.org/cellml/2.0#}"
LABEL = re.compile(r"[a-z][a-z0-9_-]{0,35}")
C_NAME = re.compile(r"[A-Za-z][A-Za-z0-9_]{0,47}")
LOCAL_INITIAL = re.compile(r"-?(?:0|[1-9][0-9]{0,7})(?:\.[0-9]{1,6})?")
INPUT_MICROS = re.compile(r"(?:0|-?[1-9][0-9]{0,9})")
UNITS = {"dimensionless", "per-sec", "l"}
LIMIT = 2_000_000_000
require = audit.require


def pattern(rx, value):
    return type(value) is str and rx.fullmatch(value) is not None


def setting(raw, existing):
    key, unit, value = raw.split("\t")
    require(len(existing) < 4 and pattern(LABEL, key) and key not in existing
            and unit in UNITS and pattern(INPUT_MICROS,value), "invalid time-zero setting")
    micros = int(value)
    require(-LIMIT <= micros <= LIMIT and (unit!="l" or micros>=0),
            "initial setting exceeds syntax or nonnegative volume bound")
    return key, unit, micros


def validate_profile(profile, requested):
    entries=profile["initial"]
    require(type(entries) is dict and 1 <= len(entries) <= 8, "too many reviewed settings")
    targets=set()
    for alias,item in entries.items():
        fields={"component","variable","unit","cellml_units","min_micros","max_micros"}
        require(pattern(LABEL,alias) and type(item) is dict and set(item)==fields
                and pattern(C_NAME,item["component"]) and pattern(C_NAME,item["variable"])
                and type(item["unit"]) is str and item["unit"] in UNITS
                and pattern(C_NAME,item["cellml_units"]), "malformed reviewed setting declaration")
        target=(item["component"],item["variable"])
        require(target not in targets, "overlapping reviewed setting targets")
        targets.add(target)
        a,b=item["min_micros"],item["max_micros"]
        require(type(a) is int and type(b) is int and -LIMIT <= a <= b <= LIMIT
                and (item["unit"]!="l" or a>=0), "wrong reviewed fixed-point range")
    for alias,(unit,micros) in requested.items():
        require(alias in entries, "unreviewed initial setting")
        item=entries[alias]
        require(item["unit"]==unit and item["min_micros"] <= micros <= item["max_micros"],
                "time-zero setting outside reviewed input scope")


def matching_element(parent, tag, name):
    choices=[e for e in parent if e.tag==NS+tag and e.attrib.get("name")==name]
    require(len(choices)==1,"reviewed CellML selector is missing or ambiguous")
    return choices[0]


def verify_declared_unit(model, item):
    decl=item["cellml_units"]
    if item["unit"]=="dimensionless":
        require(decl=="dimensionless","expected built-in dimensionless units")
    elif item["unit"]=="l":
        require(decl=="litre" and not any(
            elm.tag==NS+"units" and elm.attrib.get("name")=="litre" for elm in model
        ),"expected built-in litre units for the reviewed initial volume")
    else:
        require(decl!="dimensionless","expected inverse-second model units")
        unit=matching_element(model,"units",decl)
        require(len(unit)==1 and unit[0].tag==NS+"unit"
                and unit[0].attrib=={"units":"second","exponent":"-1"}, "expected exact inverse-second model units")


def fixed_decimal(micros):
    sign="-" if micros<0 else ""
    whole,sub=divmod(abs(micros),1_000_000)
    return f"{sign}{whole}.{sub:06d}"


def prepare(profile, requested, capture, files):
    if not requested:
        return []
    validate_profile(profile,requested)
    require(len(files)==1 and set(files)=={capture["entry"]}, "initial settings require a direct local model")
    raw=files[capture["entry"]]
    require(audit.import_links(raw)==[], "model must not import initial-setting targets")
    model=ET.fromstring(raw.decode("utf-8"))
    require(model.tag==NS+"model","initial settings require direct CellML 2.0")
    for item in profile["initial"].values():
        component=matching_element(model,"component",item["component"])
        variable=matching_element(component,"variable",item["variable"])
        require(variable.attrib.get("units")==item["cellml_units"],"initial setting has different model units")
        verify_declared_unit(model,item)
        baseline=variable.attrib.get("initial_value","")
        require(pattern(LOCAL_INITIAL,baseline),"initial target needs an explicit fixed decimal, not a reference")
        require(item["min_micros"] <= Decimal(baseline)*1_000_000 <= item["max_micros"],
                "reviewed range does not include this model's source default")
    return [(alias,unit,micros,profile["initial"][alias]["component"],profile["initial"][alias]["variable"],
             fixed_decimal(micros)) for alias,(unit,micros) in requested.items()]
