"""One fixed whole-body glucose/insulin/glucagon reference, not a medical study."""
from hashlib import sha256
import re
import xml.etree.ElementTree as ET

from private_osp_runtime import verified_file

SIZE = 7_477_881
SOURCE_PIN = "e78bb23d39ce7138f46bb876a54b43becb79bbf833e50c0cd7006f2a80eac3cb"
MEAL_PIN = "05e035d20d77894d881d78158f80dbb757f90bcb8adf46091924c66193e9c9e5"
SOURCE_PREFIX = "GIM_Healthy|"
PROTOCOL = SOURCE_PREFIX + "OGTT|MealD|Application_1|ProtocolSchemaItem|"
PLASMA = SOURCE_PREFIX + "Organism|PeripheralVenousBlood|"
OBSERVERS = {"glucose":89,"insulin":101,"glucagon":108}
UNIT = "µmol/l"
POINTS = 301


def require(flag):
    if not flag:
        raise ValueError("unverified GIM whole-body model fixture")


def archive_variant(path):
    with verified_file(path,SIZE,SOURCE_PIN) as f:
        source=f.read(SIZE+1)
    require(len(source)==SIZE)
    verify_document(source,False)
    hits=list(re.finditer(rb'<P(?=[^>]*\bid="28245")[^>]*>',source))
    require(len(hits)==1)
    m=hits[0]
    target,n=re.subn(rb'\bvalue="0"',b'value="1"',m[0])
    require(n==1)
    alternative=source[:m.start()]+target+source[m.end():]
    verify_document(alternative,True)
    return source,alternative


def unique(nodes, identifier="id"):
    result={}
    for row in nodes:
        key=row.get(identifier)
        require(key is not None and key not in result)
        result[key]=row
    return result


def verify_document(raw,meal):
    require(len(raw)==SIZE and sha256(raw).hexdigest()==(MEAL_PIN if meal else SOURCE_PIN))
    require(b"<!DOCTYPE" not in raw and b"<!ENTITY" not in raw)
    tree=ET.fromstring(raw)
    require(tree.tag=="{http://www.systems-biology.com}Simulation")
    params=unique(tree.findall("{*}ParameterList/{*}P"))
    flags={i:x for i,x in params.items() if x.get("path","").endswith("|ProtocolSchemaItem|Active")}
    require(len(flags)==17 and flags["28245"].get("path")==PROTOCOL+"Active")
    require(all(x.get("formulaId") is None and x.get("value")==("1" if meal and i=="28245" else "0")
                for i,x in flags.items()))
    minute=params["28244"]
    require(minute.get("path")==PROTOCOL+"Start time" and minute.get("value")=="0"
            and minute.get("unit")=="min" and minute.get("formulaId") is None)
    formulas=unique(tree.findall("{*}FormulaList/*"))
    e=unique(tree.findall("{*}EventList/{*}Event"))["28243"]
    f=formulas[e.get("conditionFormulaId")]
    refs=unique(f.findall("{*}ReferenceList/*"),"alias")
    require(f.findtext("{*}Equation")=="Active AND Time >= StartTime" and
            {k:x.get("id") for k,x in refs.items()}=={"StartTime":"28244","Active":"28245","Time":"0"})
    observers=unique(tree.findall("{*}ObserverList/{*}Observer"))
    for name,i in OBSERVERS.items():
        obs=observers[str(i)]
        require(obs.get("path")==PLASMA+name.title()+"|Plasma" and obs.get("unit")==UNIT
                and obs.get("persistable")=="1")
    return dict(OBSERVERS)
