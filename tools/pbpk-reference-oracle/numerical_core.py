"""Small deterministic SBML core reader for one operator-pinned benchmark only."""

from collections import defaultdict
from functools import lru_cache
import hashlib
import math
import operator
import re
import xml.etree.ElementTree as ET


MODEL = "29f3feccb710c0c4c9e832da89c63b68d8c356809dd12fdc6f1d585d679a0fe9"
CHANNELS = ("Cve_icg", "Car_icg", "Cli_plasma_icg", "LI__icg")
T = "{http://www.sbml.org/sbml/level3/version2/core}"
M = "{http://www.w3.org/1998/Math/MathML}"
D = "{http://www.sbml.org/sbml/level3/version1/distrib/version1}"
IDENTIFIER = re.compile(r"[A-Za-z_][A-Za-z_0-9]*")
MAX_MODEL = 1 << 20
OPS = {"plus": math.fsum, "times": math.prod, "divide": lambda v: operator.truediv(*v),
       "power": lambda v: operator.pow(*v), "minus": lambda v: -v[0] if len(v) == 1 else operator.sub(*v)}
ARITY = {"minus": (1, 2), "divide": (2, 2), "power": (2, 2), "plus": (1, 32), "times": (1, 32)}


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def math_node(node, depth=0):
    require(depth < 32, "unexpected MathML depth")
    if node.tag == M + "ci":
        value = (node.text or "").strip()
        require(not len(node) and IDENTIFIER.fullmatch(value), "invalid reference identifier")
        return lambda get: get(value)
    if node.tag == M + "cn":
        source = (node.text or "").strip()
        if len(node):
            require(len(node) == 1 and node[0].tag == M + "sep" and node.get("type") == "e-notation",
                    "unexpected numerical encoding")
            source += "e" + (node[0].tail or "").strip()
        value = float(source)
        require(math.isfinite(value), "nonfinite MathML number")
        return lambda _get: value
    require(node.tag == M + "apply" and len(node) >= 2 and node[0].tag.startswith(M)
            and not len(node[0]), "unsupported deterministic MathML")
    name = node[0].tag.removeprefix(M)
    require(name in OPS and ARITY[name][0] <= len(node) - 1 <= ARITY[name][1], "unsupported arithmetic shape")
    children = tuple(math_node(child, depth + 1) for child in list(node)[1:])
    return lambda get: OPS[name](tuple(child(get) for child in children))


def expression(row):
    nodes = row.findall(M + "math")
    require(len(nodes) == 1 and len(nodes[0]) == 1, "expected one supported MathML expression")
    return math_node(nodes[0][0])


def deterministic_benchmark(raw):
    require(0 < len(raw) <= MAX_MODEL and hashlib.sha256(raw).hexdigest() == MODEL
            and b"<!DOCTYPE" not in raw, "model bytes differ from the supported benchmark")
    root = ET.fromstring(raw)
    model = root.find(T + "model")
    require(root.tag == T + "sbml" and model is not None and not model.get("conversionFactor"),
            "unexpected benchmark core or conversion factors")
    by_type = lambda name: tuple(model.iter(T + name))
    require(all(not by_type(n) for n in ("event", "initialAssignment", "algebraicRule", "functionDefinition")),
            "unsupported benchmark operation")
    parent = {child: element for element in root.iter() for child in element}
    symbols = tuple(root.iter(M + "csymbol"))
    require(len(symbols) == 5, "unexpected uncertainty structure")
    for item in symbols:
        node = item
        for expected in (M + "apply", M + "math", D + "uncertParameter", D + "uncertainty"):
            node = parent[node]
            require(node.tag == expected, "non-deterministic operation outside uncertainty annotation")

    scalar, missing = {}, set()
    for group, key in (("parameter", "value"), ("compartment", "size")):
        for row in by_type(group):
            id = row.attrib["id"]
            require(id not in scalar and id not in missing, "duplicate numerical core identifier")
            if key in row.attrib:
                scalar[id] = float(row.attrib[key])
                require(math.isfinite(scalar[id]), "invalid starting number")
            else:
                missing.add(id)
    species = {s.attrib["id"]: s.attrib for s in by_type("species")}
    require(len(species) == 12 and not any("initialAmount" in s or "conversionFactor" in s for s in species.values()),
            "unexpected stable species representation")
    assign = {r.attrib["variable"]: expression(r) for r in by_type("assignmentRule")}
    rates = {r.attrib["variable"]: expression(r) for r in by_type("rateRule")}
    require(len(assign) == 37 and len(rates) == 1 and not (set(assign) | set(rates)) & set(species)
            and not set(assign) & set(rates) and missing <= set(assign), "unexpected rule obligations")
    states = tuple(key for key, s in species.items() if s["boundaryCondition"] == "false" and s["constant"] == "false")
    states += tuple(rates)
    require(len(states) == 12, "invalid state dimension")
    reactions = {}
    for row in by_type("reaction"):
        changes = defaultdict(float)
        for group, sign in (("listOfReactants", -1), ("listOfProducts", 1)):
            for ref in row.findall(T + group + "/" + T + "speciesReference"):
                name = ref.attrib["species"]
                value = float(ref.attrib["stoichiometry"])
                require(ref.attrib["constant"] == "true" and name in species and 0 < value < 32,
                        "unexpected source stoichiometry")
                if name in states:
                    changes[name] += sign * value
        reactions[row.attrib["id"]] = expression(row.find(T + "kineticLaw")), tuple(changes.items())
    require(len(reactions) == 17, "unexpected reaction count")
    return scalar, species, assign, rates, states, reactions


def system_parts(parsed, profile):
    """Return initial amounts, RHS and normalized observation for a fictional profile."""
    require(type(profile) is int and 850 <= profile <= 1150, "unsupported numerical profile")
    scalar, species, assign, rates, states, reactions = parsed
    base = dict(scalar)
    base["f_cardiac_output"] *= profile / 1000

    def environment(state=None):
        state = state or {}

        @lru_cache(None)
        def get(name):
            if name in assign:
                return assign[name](get)
            if name in species:
                attributes = species[name]
                if name not in state:
                    return 0.01 if name == "Cve_icg" else float(attributes["initialConcentration"])
                if attributes["hasOnlySubstanceUnits"] == "true":
                    return state[name]
                return state[name] / get(attributes["compartment"])
            if name in state:
                return state[name]
            if name in reactions:
                return reactions[name][0](get)
            return base[name]

        return get

    initial = environment()
    amounts = tuple(initial(name) * initial(species[name]["compartment"])
                    if name in species and species[name]["hasOnlySubstanceUnits"] == "false"
                    else initial(name) for name in states)

    def derivative(_time, row):
        get = environment(dict(zip(states, row, strict=True)))
        delta = defaultdict(float)
        for flux, coefficients in reactions.values():
            value = flux(get)
            for name, coefficient in coefficients:
                delta[name] += coefficient * value
        for name, fn in rates.items():
            delta[name] = fn(get)
        return tuple(delta[name] for name in states)

    def observe(row):
        get = environment(dict(zip(states, row, strict=True)))
        return tuple(get(name) / 0.01 for name in CHANNELS)

    return amounts, derivative, observe
