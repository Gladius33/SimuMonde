"""Numerical sensitivity branches of the same operator-sealed fixed model."""
import re
import xml.etree.ElementTree as ET

from gim_sealed_reference import require, unique

MODES = {
    "published": (b"1E-09",b"0.0001"),
    "diagnostic-100x": (b"1E-11",b"0.000001"),
    "diagnostic-1000x": (b"1E-12",b"0.0000001"),
}
SETTING_IDS = (("AbsTol","28624","28623"),("RelTol","28626","28625"))


def precision(raw,mode):
    require(mode in MODES)
    tree=ET.fromstring(raw)
    require(tree.tag=="{http://www.systems-biology.com}Simulation")
    literal_params = unique(tree.findall("{*}ParameterList/{*}P"))
    formulas = unique(tree.findall("{*}FormulaList/*"))
    solver=tree.find("{*}Solver")
    require(solver is not None)
    for (name,pid,fid),old,new in zip(SETTING_IDS,MODES["published"],MODES[mode],strict=True):
        field=solver.find("{*}"+name)
        require(field is not None and field.get("id")==pid)
        parameter=literal_params[pid]
        require(parameter.get("formulaId")==fid and parameter.get("value") is None)
        formula=formulas[fid]
        eq=formula.find("{*}Equation")
        require(formula.tag.endswith("}ExplicitFormula") and eq is not None
                and eq.text==old.decode("ascii") and len(formula)==1)
        if old!=new:
            selection=rb'<ExplicitFormula id="'+fid.encode()+rb'">\s*<Equation>'+re.escape(old)+rb'</Equation>\s*</ExplicitFormula>'
            captures=list(re.finditer(selection,raw))
            require(len(captures)==1)
            part=captures[0]
            raw=raw[:part.start()]+part[0].replace(b">"+old+b"<",b">"+new+b"<")+raw[part.end():]
    return raw, tuple(float(x) for x in MODES[mode])
