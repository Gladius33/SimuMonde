"""Restrict a reviewed volume channel to an unscaled, direct CellML 2 litre state."""
import xml.etree.ElementTree as ET

import audit_local_cellml_bundle as audit
import reviewed_cellml_initial as selector

REQUEST = "simumonde-cellml-strict-volume-observation-request-v1"
RESULT = "simumonde-cellml-strict-volume-observation-result-v1"
PROFILE = "simumonde-cellml-strict-volume-observation-profile-v1"
SCOPE = "direct-built-in-litre-no-scale-no-clinical-use"
UPPER_LITRES = 2000


def verify_observables(capture, files, channels):
    audit.require(len(files) == 1 and set(files) == {capture["entry"]},
                  "strict volume requires one direct local model")
    raw = files[capture["entry"]]
    audit.require(audit.import_links(raw) == [], "strict volume cannot follow source imports")
    model = ET.fromstring(raw.decode("utf-8"))
    ns = selector.NS
    audit.require(model.tag == ns + "model" and not any(
        elem.tag == ns + "units" and elem.attrib.get("name") == "litre" for elem in model
    ), "strict volume needs the built-in CellML 2 litre unit")
    for item in channels:
        parts = item["state"].split("/")
        audit.require(len(parts) == 2 and item["unit"] == "l" and item["scale"] == 1
                      and 0 <= item["lower"] < item["upper"] <= UPPER_LITRES,
                      "strict volume does not accept scale, nested selectors or negative bounds")
        component = selector.matching_element(model, "component", parts[0])
        variable = selector.matching_element(component, "variable", parts[1])
        audit.require(variable.attrib.get("units") == "litre",
                      "strict volume requires the direct built-in litre declaration")
