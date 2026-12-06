"""Generate one closed, strictly inert numerical transport model in SBML."""
from dataclasses import dataclass
import math
import re
from xml.sax.saxutils import escape

SCHEMA = "simumonde-inert-exchange-request-v1"
PROGRAM_SCHEMA = "simumonde-inert-exchange-program-v1"
PROGRAM_RESULT = "simumonde-native-inert-exchange-program-v1"
PROGRAM_BOUNDARY = "sample-before-rate-change"
LIMIT = 4096
MAX_SAMPLES = 24
MAX_CHANGES = 5
NUMBER = re.compile(r"[0-9]+(?:\.[0-9]+)?\Z")
TIME = re.compile(r"0|[1-9][0-9]{0,5}\Z")


def require(ok, message):
    if not ok:
        raise ValueError(message)


@dataclass(frozen=True)
class Case:
    amount_a: float
    amount_b: float
    rate_per_sec: float
    grid_ms: tuple
    changes: tuple = ()


def parse(raw):
    require(isinstance(raw, bytes) and 0 < len(raw) <= LIMIT
            and raw.isascii() and raw.endswith(b"\n"), "invalid inert request size or encoding")
    lines = raw[:-1].decode("ascii").split("\n")
    require(5 <= len(lines) <= 3+MAX_SAMPLES+MAX_CHANGES and lines[0] in (SCHEMA, PROGRAM_SCHEMA),
            "invalid inert request schema")
    programmed = lines[0] == PROGRAM_SCHEMA
    initial = lines[1].split("\t")
    rate = lines[2].split("\t")
    require(len(initial) == 3 and initial[0] == "initial-inert-amount"
            and len(rate) == 2 and rate[0] == "forward-rate-per-sec", "invalid numerical model controls")
    require(all(len(s) <= 24 and NUMBER.fullmatch(s) for s in (*initial[1:], rate[1])),
            "invalid decimal input")
    a,b,k = map(float, (*initial[1:], rate[1]))
    require(all(map(math.isfinite, (a,b,k))) and min(a,b) >= 0 and 0 < a+b <= 1e6
            and 0 <= k <= 3 and (programmed or k > 0), "outside bounded inert model")
    grid,changes = [],[]
    for line in lines[3:]:
        item = line.split("\t")
        if item[0] == "change-rate":
            require(programmed and not grid and len(changes)<MAX_CHANGES
                    and len(item)==3 and TIME.fullmatch(item[1]) and len(item[2])<=24 and NUMBER.fullmatch(item[2]),
                    "invalid inert rate boundary")
            at,level=int(item[1]),float(item[2])
            require(0<at<=120000 and 0<=level<=3 and (not changes or at>changes[-1][0]),
                    "unordered or unbounded inert change")
            changes.append((at,level))
            continue
        require(len(grid)<MAX_SAMPLES and len(item)==2 and item[0]=="sample-ms" and TIME.fullmatch(item[1]),
                "invalid sample")
        at = int(item[1])
        require(at <= 120000 and (at > grid[-1] if grid else at == 0), "invalid elapsed grid")
        grid.append(at)
    require(len(grid)>=2 and (not programmed or
            (bool(changes) and all(t in grid and t<grid[-1] for t,_ in changes))),
            "inert schedule boundaries must appear before the final sample")
    return Case(a,b,k,tuple(grid),tuple(changes))


def sbml(case):
    """No arbitrary SBML, file loaders, URLs, genes, drugs or organism data."""
    a,b,k = (escape(format(x,".17g")) for x in (case.amount_a,case.amount_b,case.rate_per_sec))
    return f'''<?xml version="1.0" encoding="UTF-8"?>
<sbml xmlns="http://www.sbml.org/sbml/level3/version2/core" level="3" version="2">
  <model id="inert_transfer" substanceUnits="mole" timeUnits="second">
    <listOfUnitDefinitions>
      <unitDefinition id="per_second"><listOfUnits><unit kind="second" exponent="-1" scale="0" multiplier="1"/></listOfUnits></unitDefinition>
    </listOfUnitDefinitions>
    <listOfCompartments><compartment id="v" size="1" spatialDimensions="3" units="litre" constant="true"/></listOfCompartments>
    <listOfSpecies>
      <species id="A" compartment="v" initialAmount="{a}" hasOnlySubstanceUnits="true" substanceUnits="mole" boundaryCondition="false" constant="false"/>
      <species id="B" compartment="v" initialAmount="{b}" hasOnlySubstanceUnits="true" substanceUnits="mole" boundaryCondition="false" constant="false"/>
    </listOfSpecies>
    <listOfParameters><parameter id="k" value="{k}" units="per_second" constant="true"/></listOfParameters>
    <listOfReactions><reaction id="transfer" reversible="false">
      <listOfReactants><speciesReference species="A" stoichiometry="1" constant="true"/></listOfReactants>
      <listOfProducts><speciesReference species="B" stoichiometry="1" constant="true"/></listOfProducts>
      <kineticLaw><math xmlns="http://www.w3.org/1998/Math/MathML"><apply><times/><ci>k</ci><ci>A</ci></apply></math></kineticLaw>
    </reaction></listOfReactions>
  </model>
</sbml>
'''


def evaluate(case):
    # This dependency is optional and is never imported for parsing/verification.
    import roadrunner
    require(roadrunner.__version__ == "2.11.0", "unsupported independent solver version")
    engine = roadrunner.RoadRunner(sbml(case))
    engine.setIntegrator("cvode")
    engine.integrator.absolute_tolerance = 1e-11
    engine.integrator.relative_tolerance = 1e-10
    def segment(grid):
        output = engine.simulate(times=[ms/1000 for ms in grid], selections=["time","A","B"])
        require(output.shape == (len(grid),3) and list(output.colnames)==["time","A","B"],
                "unexpected external solver output")
        return [tuple(map(float,row)) for row in output]
    if not case.changes:
        return segment(case.grid_ms)
    start=0
    values=[]
    for end,level in (*case.changes,(case.grid_ms[-1],None)):
        stop=case.grid_ms.index(end)
        part=segment(case.grid_ms[start:stop+1])
        if values:
            require(values[-1]==part[0], "native solver changed the boundary state between phases")
            values.extend(part[1:])
        else:
            values.extend(part)
        if level is not None:
            engine["k"]=level
        start=stop
    return values


def reference(case):
    from decimal import Decimal, localcontext

    with localcontext() as ctx:
        ctx.prec = 70
        a,b,k = (Decimal(format(v, ".17g")) for v in (case.amount_a,case.amount_b,case.rate_per_sec))
        out = []
        exposure=Decimal(0)
        previous=Decimal(0)
        changes=dict(case.changes)
        for ms in case.grid_ms:
            t = Decimal(ms) / Decimal(1000)
            exposure += k * (t-previous)
            left = a * (-exposure if case.changes else -k*t).exp()
            if ms in changes:
                k=Decimal(format(changes[ms],".17g"))
            previous=t
            right = b + (a - left)
            out.append((float(t),float(left),float(right)))
    return out


def verify_rows(case, rows):
    """Check time, bounded positivity, conserved stock and independent exponential."""
    expected = reference(case)
    require(isinstance(rows, list) and len(rows) == len(expected), "wrong numerical row count")
    stock = case.amount_a + case.amount_b
    limit = 2e-8 * max(stock,1.0)
    maximum = [0.,0.]
    mass_error = 0.
    previous = None
    negative_within_limit = 0
    for row, (want_t,want_a,want_b) in zip(rows,expected,strict=True):
        require(isinstance(row,(tuple,list)) and len(row) == 3
                and all(type(v) in (float,int) and math.isfinite(v) for v in row),
                "invalid numerical row")
        t,a,b = row
        require(abs(t-want_t) <= 1e-12 and min(a,b) >= -limit, "invalid clock or stock")
        if previous is not None:
            require(previous[0] + limit >= a and previous[1] - limit <= b, "wrong flow direction")
        previous = (a,b)
        negative_within_limit += int(a < 0) + int(b < 0)
        da,db = abs(a-want_a),abs(b-want_b)
        imbalance = abs((a+b)-stock)
        require(max(da,db,imbalance)<=limit,"solver disagrees with the inert analytic reference")
        maximum = [max(maximum[0],da),max(maximum[1],db)]
        mass_error = max(mass_error,imbalance)
    return {"reference": "independent-decimal-70-closed-form", "quantity_unit": "mol", "time_unit": "s",
            "compared_points": len(rows), "absolute_stock_error_limit": limit,
            "maximum_per_pool_absolute_errors": maximum, "maximum_total_stock_error": mass_error,
            "negative_within_limit": negative_within_limit}
