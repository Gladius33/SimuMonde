"""Restrict a reviewed volume channel to an unscaled, direct CellML 2 litre state."""
import xml.etree.ElementTree as ET

import audit_local_cellml_bundle as audit
import reviewed_cellml_initial as selector

REQUEST = "simumonde-cellml-strict-volume-observation-request-v1"
RESULT = "simumonde-cellml-strict-volume-observation-result-v1"
PROFILE = "simumonde-cellml-strict-volume-observation-profile-v1"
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


def _clock_seconds(model):
    ns = selector.NS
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
            audit.require(variable.attrib.get("units") == "second",
                          "strict volume clock must use the built-in second unit")
            checked.add(fields[0])
            clocks.add((comp, name))
    audit.require(len(clocks) == 1 and checked == set(model.iter(MATH + "diff")),
                  "strict volume needs exactly one reviewed second-based model clock")


def verify_clock_seconds(capture, files):
    _clock_seconds(_model(capture, files))


def verify_observables(capture, files, channels):
    model = _model(capture, files)
    _clock_seconds(model)
    for item in channels:
        parts = item["state"].split("/")
        audit.require(len(parts) == 2 and item["unit"] == "l" and item["scale"] == 1
                      and 0 <= item["lower"] < item["upper"] <= UPPER_LITRES,
                      "strict volume does not accept scale, nested selectors or negative bounds")
        component = selector.matching_element(model, "component", parts[0])
        variable = selector.matching_element(component, "variable", parts[1])
        audit.require(variable.attrib.get("units") == "litre",
                      "strict volume requires the direct built-in litre declaration")
