"""Read the active timing conditions of the sole pinned incretin model export."""
from dataclasses import dataclass
import re
import xml.etree.ElementTree as ET

from incretins_reference import PREFIX, ROOT, require


@dataclass(frozen=True)
class Event:
    name: str
    start: int
    duration: int | None


APPLICATIONS = {
    "oral-reference": "po_Sitagliptin|Sitagliptin_tablet|",
    "infuse-glp1": "iv infusion_GLP1|",
    "infuse-gip": "iv infusion_GIP|",
    "bolus-glp1": "iv bolus_GLP1|",
    "bolus-gip": "iv bolus_GIP|",
}
PARAM = PREFIX + "Applications|"


def index(rows, key):
    result = {}
    for row in rows:
        identity = row.get(key)
        require(identity is not None and identity not in result)
        result[identity] = row
    return result


def direct(row, unit, max_value):
    value = row.get("value", "")
    require(row.get("unit") == unit and re.fullmatch(r"0|[1-9][0-9]{0,5}", value))
    require(not any("formula" in key.lower() for key in row.attrib))
    n = int(value)
    require(n <= max_value)
    return n


def event_references(tree):
    formulas = index(tree.findall("{*}FormulaList/*"), "id")
    events = []
    for event in tree.findall("{*}EventList/{*}Event"):
        require(event.get("conditionFormulaId") in formulas)
        expression = formulas[event.get("conditionFormulaId")]
        if not expression.tag.endswith("}ExplicitFormula") and expression.tag != "ExplicitFormula":
            continue
        equation = expression.findtext("{*}Equation")
        require(type(equation) is str)
        if equation in ("Time=StartTime", "Active AND Time>=StartTime",
                        "Active AND Time>=StartTime+InfusionTime"):
            refs = index(expression.findall("{*}ReferenceList/*"),"alias")
            require(all(r.get("id") for r in refs.values()))
            events.append((equation, {a: r.get("id") for a,r in refs.items()}))
    return events


def inventory(raw):
    tree = ET.fromstring(raw)
    require(tree.tag == ROOT)
    all_params = tree.findall("{*}ParameterList/{*}P")
    selected = index([p for p in all_params if any(
        p.get("path","").startswith(PARAM + token) for token in APPLICATIONS.values())
        and p.get("path","").endswith(("|Start time","|Infusion time","|Active"))], "path")
    events = event_references(tree)

    def structure(expression, keys):
        require(sum(eq==expression and refs==keys for eq,refs in events)==1)

    enabled, disabled = [], []
    for label, token in APPLICATIONS.items():
        path = PARAM + token
        item = path+"Application_1|ProtocolSchemaItem|"
        start_row = selected[item+"Start time"]
        start = direct(start_row,"min",2000)
        refs = {"StartTime":start_row.get("id"),"Time":"0"}
        if label == "oral-reference":
            structure("Time=StartTime", refs)
            enabled.append(Event(label,start,None))
            continue
        active_row = selected[path+"Active"]
        active = direct(active_row,None,1)
        refs["Active"] = active_row.get("id")
        structure("Active AND Time>=StartTime", refs)
        duration = None
        if label.startswith("infuse-"):
            duration_row = selected[item+"Infusion time"]
            duration = direct(duration_row,"min",2000)
            require(duration > 0)
            structure("Active AND Time>=StartTime+InfusionTime",
                      {**refs,"InfusionTime":duration_row.get("id")})
        if active:
            enabled.append(Event(label,start,duration))
        else:
            disabled.append(label)
    require(len(enabled)>1)
    anchor = enabled[0].start
    return anchor, tuple(Event(e.name,e.start-anchor,e.duration) for e in enabled[1:]), tuple(disabled)
