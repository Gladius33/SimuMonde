"""Restrict a reviewed volume channel to an unscaled, direct CellML 2 litre state."""
import xml.etree.ElementTree as ET

import audit_local_cellml_bundle as audit
import reviewed_cellml_initial as selector

REQUEST = "simumonde-cellml-strict-volume-observation-request-v1"
RESULT = "simumonde-cellml-strict-volume-observation-result-v1"
PROFILE = "simumonde-cellml-strict-volume-observation-profile-v1"
CLOCK_REQUEST = "simumonde-cellml-volume-clocked-observation-request-v1"
CLOCK_RESULT = "simumonde-cellml-volume-clocked-observation-result-v1"
CLOCK_PROFILE = "simumonde-cellml-volume-clocked-observation-profile-v1"
CLOCK_SEGMENT_REQUEST = "simumonde-cellml-volume-clocked-segment-request-v1"
CLOCK_SEGMENT_RESULT = "simumonde-cellml-volume-clocked-segment-result-v1"
CLOCK_SEGMENT_PROFILE = "simumonde-cellml-volume-clocked-segment-profile-v1"
SCOPE = "direct-built-in-litre-no-scale-no-clinical-use"
UPPER_LITRES = 2000


MATH = "{http://www.w3.org/1998/Math/MathML}"

def _model(capture, files):
    audit.require(len(files) == 1 and set(files) == {capture["entry"]},
                  "strict volume requires one direct local model")
    raw = files[capture["entry"]]
    audit.require(audit.import_links(raw) == [], "strict volume cannot follow source imports")
    model = ET.fromstring(raw.decode("utf-8"))
    ns = selector.NS
    audit.require(model.tag == ns + "model" and not any(
        elem.attrib.get("name") in {"litre", "second"} for elem in model.iter(ns + "units")
    ), "strict volume needs the built-in CellML 2 litre and second units")
    return model


def _clock_scale(model, expected):
    ns = selector.NS
    if expected == "minute":
        minute = selector.matching_element(model, "units", "minute")
        audit.require(len(minute) == 1 and minute[0].tag == ns + "unit"
                      and minute[0].attrib == {"units": "second", "multiplier": "60"},
                      "reviewed minute must be exactly 60 built-in seconds")
    else:
        audit.require(expected == "second", "unsupported reviewed model clock")
    clocks, checked = set(), set()
    for comp in model.findall(ns + "component"):
        for formula in comp.iter(MATH + "apply"):
            fields = list(formula)
            if not fields or fields[0].tag != MATH + "diff":
                continue
            bound = [item for item in fields[1:] if item.tag == MATH + "bvar"]
            audit.require(len(bound) == 1 and len(bound[0]) == 1
                          and bound[0][0].tag == MATH + "ci",
                          "strict volume requires a direct differential time variable")
            name = (bound[0][0].text or "").strip()
            audit.require(selector.pattern(selector.C_NAME, name),
                          "strict volume has an invalid time variable")
            variable = selector.matching_element(comp, "variable", name)
            audit.require(variable.attrib.get("units") == expected,
                          "strict volume clock differs from the exact selected declaration")
            checked.add(fields[0])
            clocks.add((comp, name))
    audit.require(len(clocks) == 1 and checked == set(model.iter(MATH + "diff")),
                  "strict volume needs exactly one reviewed model clock")
    return 60 if expected == "minute" else 1


def verify_clock_seconds(capture, files):
    return _clock_scale(_model(capture, files), "second")


def verify_observables(capture, files, channels, *, model_clock="second"):
    model = _model(capture, files)
    scale = _clock_scale(model, model_clock)
    for item in channels:
        parts = item["state"].split("/")
        audit.require(len(parts) == 2 and item["unit"] == "l" and item["scale"] == 1
                      and 0 <= item["lower"] < item["upper"] <= UPPER_LITRES,
                      "strict volume does not accept scale, nested selectors or negative bounds")
        component = selector.matching_element(model, "component", parts[0])
        variable = selector.matching_element(component, "variable", parts[1])
        audit.require(variable.attrib.get("units") == "litre",
                      "strict volume requires the direct built-in litre declaration")
    return scale
