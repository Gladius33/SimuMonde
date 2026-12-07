"""A traced model-article clock alignment; not the source export or a patient model."""
from hashlib import sha256
import re

from incretins_protocol_inventory import Event, PARAM, inventory
from incretins_reference import INPUT, SOURCE_SHA256, require

FIGURE_BRANCH_PINS = {
    "control":"151600feae2e10cbaac2a32615ad82deeac358d83d82ef285a43df5b15c2dbe1",
    "middle":"7e11e62314ae3d39041965f181af2445a9f46301529f65b71b90b906a6d91a85",
    "upper":"6a93091e9fb862014dee0c494341f661194c1859485461785d50ecaa5a5d58b4",
}
FIGURE_LABELS = {"control":b"0","middle":b"25e-6","upper":b"200e-6"}
ORIGINAL = (40,(Event("infuse-glp1",40,360),Event("infuse-gip",40,360)),("bolus-glp1","bolus-gip"))
ALIGNED = (40,(Event("infuse-glp1",20,360),),("infuse-gip","bolus-glp1","bolus-gip"))


def _patch_literal(raw,node_id,path,unit,value):
    pattern = rb'<P(?=[^>]*\bid="'+str(node_id).encode("ascii")+rb'")[^>]*>'
    choices = list(re.finditer(pattern,raw))
    require(len(choices)==1)
    first,last = choices[0].span()
    tag = raw[first:last]
    require(b'path="'+path.encode("ascii")+b'"' in tag and b'formulaId=' not in tag)
    require(b"unit=" not in tag if unit is None else b'unit="'+unit.encode("ascii")+b'"' in tag)
    changed,count = re.subn(rb'\bvalue="[^"]+"',b'value="'+value+b'"',tag)
    require(count==1 and changed!=tag)
    return raw[:first]+changed+raw[last:]


def align(raw):
    require(sha256(raw).hexdigest()==SOURCE_SHA256 and inventory(raw)==ORIGINAL)
    work = _patch_literal(raw,61287,PARAM+"iv infusion_GLP1|Application_1|ProtocolSchemaItem|Start time","min",b"60")
    work = _patch_literal(work,61334,PARAM+"iv infusion_GIP|Active",None,b"0")
    require(inventory(work)==ALIGNED)
    variants = {k:_patch_literal(work,61468,INPUT,"kg",v) for k,v in FIGURE_LABELS.items()}
    for k,data in variants.items():
        require(sha256(data).hexdigest()==FIGURE_BRANCH_PINS[k] and inventory(data)==ALIGNED)
    return variants
