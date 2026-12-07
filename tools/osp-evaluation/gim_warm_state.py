"""Bound numerical state carryover on the pinned stock GIM, not physiological validation."""
from dataclasses import dataclass
from hashlib import sha256
import math
import re
import struct
import xml.etree.ElementTree as ET

from gim_sealed_reference import require, verify_document

WARM = 1000
NATIVE_END = 1300
TOLERANCE = 0.001
FLOOR = 1e-12
NON_NEGATIVE_OUTPUT_NOTE = "observations-are-not-internal-solver-states"
TAGS = re.compile(rb'<V(?=\s)[^>]*>')
IDENTIFIER = re.compile(rb'\bid="([0-9]+)"')


@dataclass(frozen=True)
class Plan:
    source: bytes
    literal: dict
    formulas: frozenset


def parse(source):
    verify_document(source,False)
    literal,formula,seen={},{},set()
    for node in ET.fromstring(source).findall("{*}VariableList/{*}V"):
        k=node.get("id","")
        require(re.fullmatch(r"[1-9][0-9]{0,5}",k))
        k=int(k)
        require(k not in seen and node.get("persistable")=="0")
        seen.add(k)
        value=node.get("value")
        expression=node.get("initialValueFormulaId")
        require((value is not None)!=(expression is not None))
        if value is not None:
            allowed=node.get("negativeValuesAllowed","1")
            require(allowed in ("0","1") and math.isfinite(float(value)) and node.get("unit") is not None)
            literal[k]=(allowed=="1",node.get("name",""),node.get("unit"))
        else:
            require(re.fullmatch(r"[1-9][0-9]{0,5}",expression))
            formula[k]=expression
    require(len(literal)==1073 and len(formula)==27 and set(literal).isdisjoint(formula))
    return Plan(source,literal,frozenset(formula))


def set_literal(raw, variable_ids, action):
    seen=set()
    def apply(m):
        tag=m[0]
        idm=IDENTIFIER.search(tag)
        require(idm is not None)
        k=int(idm[1])
        if k not in variable_ids:
            return tag
        require(k not in seen and b"initialValueFormulaId=" not in tag and b'\x00' not in tag)
        seen.add(k)
        return action(k,tag)
    out=TAGS.sub(apply,raw)
    require(seen==set(variable_ids))
    return out


def instrument(plan):
    def record(_,tag):
        require(tag.count(b'persistable="0"')==1)
        return tag.replace(b'persistable="0"',b'persistable="1"')
    long=set_literal(plan.source,plan.literal,record)
    before=((b'<EndTime>300</EndTime>',b'<EndTime>1300</EndTime>'),
            (b'<NumberOfTimePoints>301</NumberOfTimePoints>',b'<NumberOfTimePoints>1301</NumberOfTimePoints>'))
    for a,b in before:
        require(long.count(a)==1)
        long=long.replace(a,b)
    return long


def seed(plan, states):
    require(set(states)==set(plan.literal))
    for k,value in states.items():
        permitted,name,unit=plan.literal[k]
        require(type(value) is float and math.isfinite(value) and (permitted or value>=0))
    def write(k,tag):
        value=format(states[k],".17g").encode("ascii")
        edited,n=re.subn(rb'\bvalue="[^"]+"',b'value="'+value+b'"',tag)
        require(n==1)
        return edited
    new=set_literal(plan.source,plan.literal,write)
    seen={}
    for node in ET.fromstring(new).findall("{*}VariableList/{*}V"):
        k=int(node.get("id"))
        if k in states:
            seen[k]=struct.pack("<d",float(node.get("value")))
    require(seen=={k:struct.pack("<d",v) for k,v in states.items()})
    return new


def state_digest(states):
    return sha256(b"".join(struct.pack("<Id",i,v) for i,v in sorted(states.items()))).hexdigest()


def compare(continuous, resumed, stock):
    require(len(continuous)==NATIVE_END+1 and len(resumed)==len(stock)==301)
    require(all(math.isfinite(x) and x>=0 for x in (*continuous,*resumed,*stock)))
    settled=continuous[WARM:NATIVE_END+1]
    error=max(abs(a-b)/max(abs(b),FLOOR) for a,b in zip(resumed,settled,strict=True))
    return {"points":len(resumed),"fractional_max_error":error,
            "in_band":all(abs(a-b)<=FLOOR+TOLERANCE*abs(b) for a,b in zip(resumed,settled,strict=True)),
            "unseeded_prefix_byte_exact":all(struct.pack("<d",a)==struct.pack("<d",b)
                                              for a,b in zip(stock,continuous[:301],strict=True))}
