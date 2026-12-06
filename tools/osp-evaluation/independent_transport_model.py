"""Decode exact anonymous OSP case-study equations without using the OSP engine."""
import ast
from dataclasses import dataclass
import math
import operator
import re
import xml.etree.ElementTree as ET

from native_transport_worker import STATE_IDS, OBSERVER_IDS, SAMPLE_COUNT
from private_osp_runtime import require
from transport_reference import FIXTURES, FIXTURE_LIMIT, verified_bytes

NS = "{http://www.systems-biology.com}"
ARITHMETIC = {ast.Add:operator.add,ast.Sub:operator.sub,ast.Mult:operator.mul,ast.Div:operator.truediv}


def select(node, tag):
    only=node.findall(NS+tag)
    require(len(only)==1,"missing or duplicate fixed model member")
    return only[0]


def identifier(value):
    require(isinstance(value,str) and re.fullmatch(r"[0-9]{1,4}",value),"invalid fixed member identifier")
    return int(value)


def compile_arithmetic(text, aliases):
    require(isinstance(text,str) and 0 < len(text.strip()) <= 160,"invalid fixed formula size")
    normalized=re.sub(r"(?<=[0-9]),(?=[0-9])",".",text.strip())
    try:
        tree=ast.parse(normalized,mode="eval")
    except SyntaxError as error:
        raise ValueError("invalid fixed arithmetic formula") from error
    require(len(list(ast.walk(tree)))<=80,"fixed formula is too complex")

    def expression(n):
        if isinstance(n,ast.Constant) and type(n.value) in (int,float):
            value=float(n.value)
            require(math.isfinite(value) and abs(value)<=1e12,"invalid fixed formula literal")
            return ("number",value)
        if isinstance(n,ast.Name):
            require(n.id in aliases,"unknown fixed formula symbol")
            return aliases[n.id]
        if isinstance(n,ast.UnaryOp) and isinstance(n.op,ast.USub):
            return ("neg",expression(n.operand))
        if isinstance(n,ast.BinOp) and type(n.op) in ARITHMETIC:
            return ("bin",type(n.op),expression(n.left),expression(n.right))
        raise ValueError("unsupported fixed formula operator")

    return expression(tree.body)


def interpret(node,value_of):
    match node:
        case ("number",value):
            return value
        case ("state" | "parameter",identifier):
            return value_of(node[0],identifier)
        case ("neg",argument):
            return -interpret(argument,value_of)
        case ("bin",method,left,right):
            return ARITHMETIC[method](interpret(left,value_of),interpret(right,value_of))
        case _:
            raise ValueError("unknown compiled fixed expression")


@dataclass(frozen=True)
class Model:
    formulae: dict
    initial_ids: dict
    rhs_ids: dict
    observer_ids: dict
    parameter_ids: dict
    event_state: int
    event_time_formula: int
    event_update_formula: int
    grid: tuple

    def frame(self, t, values=None):
        state = None if values is None else dict(zip(STATE_IDS, values, strict=True))
        cache,seen={},set()

        def value_of(kind, identifier):
            if identifier==0 and kind=="parameter":
                return t
            if kind=="state" and state is not None:
                return state[identifier]
            table=self.initial_ids if kind=="state" else self.parameter_ids
            return equation(table[identifier])

        def equation(formula):
            if formula not in cache:
                require(formula not in seen and len(seen)<96,"cyclic model equation")
                seen.add(formula)
                result=interpret(self.formulae[formula],value_of)
                require(math.isfinite(result),"nonfinite independent model state")
                cache[formula]=result
                seen.remove(formula)
            return cache[formula]
        return equation

    def initial_state(self):
        frame=self.frame(0.)
        return tuple(frame(self.initial_ids[i]) for i in STATE_IDS)

    def event_time(self):
        return self.frame(0.)(self.event_time_formula)

    def after_event(self,t,values):
        out=list(values)
        out[STATE_IDS.index(self.event_state)]=self.frame(t,values)(self.event_update_formula)
        return tuple(out)

    def derivatives(self,t,values):
        frame=self.frame(t,values)
        return tuple(math.fsum(frame(f) for f in self.rhs_ids[i]) for i in STATE_IDS)

    def observe(self,t,values):
        frame=self.frame(t,values)
        return tuple(frame(self.observer_ids[i]) for i in OBSERVER_IDS)


def load_model(fixture_root, variant):
    require(variant in FIXTURES,"unknown fixed reference variant")
    filename,digest=FIXTURES[variant]
    raw=verified_bytes(fixture_root/filename,FIXTURE_LIMIT,digest)
    require(b"<!" not in raw,"unsupported XML declaration")
    root=ET.fromstring(raw)
    require(root.tag==NS+"Simulation","wrong immutable fixture root")
    formulae={}
    event_expression=None
    for row in select(root,"FormulaList"):
        require(row.tag==NS+"ExplicitFormula","unknown fixed equation member")
        i=identifier(row.get("id"))
        equation=select(row,"Equation").text
        aliases={}
        for label,tag,key in (("ParameterList","P","parameter"),("VariableList","V","state")):
            for column in select(row,label):
                alias=column.get("alias")
                require(column.tag==NS+tag and isinstance(alias,str) and alias.isascii()
                        and alias.isidentifier() and alias not in aliases,"invalid fixed formula alias")
                aliases[alias]=(key,identifier(column.get("id")))
        require(i not in formulae and (i != 17 or event_expression is None),
                "duplicate fixed formula id")
        if i==17:
            require(equation.strip()=="Time = StartTime" and aliases=={"Time":("parameter",0),
                    "StartTime":("parameter",16)},"unexpected fixed event condition")
            event_expression=16
        else:
            formulae[i]=compile_arithmetic(equation,aliases)

    initial,rhs={},{}
    for node in select(root,"VariableList"):
        i=identifier(node.get("id"))
        require(node.tag==NS+"V" and i not in initial and float(select(node,"ScaleFactor").text)==1.,
                "unsupported fixed state scaling or identity")
        initial[i]=identifier(node.get("initialValueFormulaId"))
        group=select(node,"RHSFormulaList")
        require(all(f.tag==NS+"RHSFormula" for f in group),"invalid fixed derivative list")
        rhs[i]=tuple(identifier(f.get("id")) for f in group)
    require(tuple(initial)==STATE_IDS,"fixed species inventory differs")

    def select_idmap(node,tag):
        result={}
        for row in node:
            member=identifier(row.get("id"))
            require(row.tag==NS+tag and member not in result,"invalid fixed quantity")
            result[member]=identifier(row.get("formulaId"))
        return result

    observers=select_idmap(select(root,"ObserverList"),"Observer")
    parameters=select_idmap(select(root,"ParameterList"),"P")
    require(tuple(observers)==OBSERVER_IDS and 0 not in parameters and event_expression in parameters,
            "fixed observer or time source differs")
    events=select(root,"EventList")
    event=select(events,"Event")
    assignments=select(event,"AssignmentList")
    assignment=select(assignments,"Assignment")
    require(len(events)==len(assignments)==1 and event.get("oneTime")=="1"
            and identifier(event.get("conditionFormulaId"))==17 and assignment.get("useAsValue")=="1",
            "unsupported fixed event semantics")
    target=identifier(assignment.get("objectId"))
    update=identifier(assignment.get("newFormulaId"))
    require(target in initial and update in formulae,"invalid fixed assignment target")
    require(all(i in formulae for i in [*initial.values(),*observers.values(),*parameters.values(),
            *(i for values in rhs.values() for i in values)]),"unknown fixed formula reference")
    schema=select(root,"OutputSchema")
    intervals=select(schema,"OutputIntervalList")
    interval=select(intervals,"OutputInterval")
    fixed=select(schema,"OutputTimeList")
    lower=float(select(interval,"StartTime").text)
    upper=float(select(interval,"EndTime").text)
    count=int(select(interval,"NumberOfTimePoints").text)
    special=float(select(fixed,"OutputTime").text)
    require(len(intervals)==len(fixed)==1 and interval.get("distribution")=="Uniform"
            and (lower,upper,count,special)==(0.,1440.,240,10.),"unexpected fixed output grid")
    grid=tuple(sorted([lower+(upper-lower)*i/(count-1) for i in range(count)]+[special]))
    require(len(grid)==SAMPLE_COUNT and len(set(grid))==len(grid),"invalid fixed dates")
    return Model(formulae,initial,rhs,observers,parameters,target,parameters[event_expression],update,grid)
