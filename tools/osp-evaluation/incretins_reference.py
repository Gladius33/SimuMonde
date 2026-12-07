"""Private access to one published, pinned SimModel endocrine example only."""
from hashlib import sha256
import re
import xml.etree.ElementTree as ET
import zipfile

from private_osp_runtime import verified_file

ARCHIVE_SHA256 = "eb8c962146a00777aede2dcb74540bba92c164a8773ade118e7c547464a7805f"
SOURCE_SHA256 = "88e1d9a4b33d599808f5e53ed38588820bc6e05ef074f88dd5b65ca6f51f1106"
SOURCE_SIZE = 17_681_513
SOURCE_NAME = "Models_XML/Andersen_2018_placebo.xml"
BRANCH_PINS = {
    "control": "d1aba57fb14ff7cbb1b7e6883c5bfab4c49282835ebbee8e17199b5bdd967d8a",
    "contrast": "2a869e35cade8fb7e921ebf4e0010735ed7887f1717161324348852b37f5bcca",
}
ROOT = "{http://www.systems-biology.com}Simulation"
# Same underlying variable selected in upstream Figure_6.R. The model path name
# and figure caption cannot establish which clinical amount was represented.
PREFIX = "Andersen_2018_placebo|"
INPUT = PREFIX + "Applications|po_Sitagliptin|Sitagliptin_tablet|Application_1|ProtocolSchemaItem|Dose"
PARAMETER_ID = "61468"
PATHS = {
    "exposure": ("Organism|PeripheralVenousBlood|Sitagliptin|Plasma (Peripheral Venous Blood)", "µmol/l"),
    "active_glp1": ("Organism|PeripheralVenousBlood|GLP-1_7-36-amide|Plasma (Arterialized Peripheral Venous Blood)", "µmol/l"),
    "active_gip": ("Organism|PeripheralVenousBlood|GIP_1-42|Plasma (Arterialized Peripheral Venous Blood)", "µmol/l"),
    "target_occupancy": ("Organism|VenousBlood|Plasma|Sitagliptin-DPP4_plasma Complex|Receptor Occupancy-Sitagliptin-DPP4_plasma Complex", None),
}


def require(ok):
    if not ok:
        raise ValueError("unverified published endocrine model")


def read_source(archive):
    with verified_file(archive, 60_000_000, ARCHIVE_SHA256) as fp:
        with zipfile.ZipFile(fp) as entries:
            members = [x for x in entries.infolist() if x.filename == SOURCE_NAME]
            require(len(members) == 1 and not members[0].is_dir() and members[0].file_size == SOURCE_SIZE)
            with entries.open(members[0]) as source:
                raw = source.read(SOURCE_SIZE + 1)
    require(len(raw) == SOURCE_SIZE and sha256(raw).hexdigest() == SOURCE_SHA256)
    require(b"<!DOCTYPE" not in raw and b"<!ENTITY" not in raw)
    return raw


def select(tree):
    require(tree.tag == ROOT)
    out = {}
    for key, (path, unit) in PATHS.items():
        candidates = [x for x in tree.findall("{*}ObserverList/{*}Observer")
                      if x.get("path") == PREFIX + path and x.get("persistable") == "1"]
        require(len(candidates) == 1 and candidates[0].get("unit") == unit)
        spec = candidates[0].get("id", "")
        require(re.fullmatch(r"[1-9][0-9]{0,5}", spec))
        out[key] = int(spec)
    require(len(set(out.values())) == len(out))
    return out


def replace_input(raw, input_ascii):
    # This fixture has two fixed numerical branches from the authors' script.
    # No arbitrary request values or drug amounts are accepted.
    require(input_ascii in (b"0", b"200e-6") and sha256(raw).hexdigest() == SOURCE_SHA256)
    tree = ET.fromstring(raw)
    require(tree.tag == ROOT)
    nodes = [p for p in tree.findall("{*}ParameterList/{*}P") if p.get("path") == INPUT]
    require(len(nodes) == 1)
    node = nodes[0]
    require(node.get("id") == PARAMETER_ID and node.get("unit") == "kg"
            and not any("formula" in key.lower() for key in node.attrib))
    tags = list(re.finditer(rb'<P(?=[^>]*\bid="61468")[^>]*>', raw))
    require(len(tags) == 1 and INPUT.encode("ascii") in tags[0][0])
    before, after = tags[0].span()
    changed, n = re.subn(rb'\bvalue="[^"]+"', b'value="'+input_ascii+b'"', tags[0][0])
    require(n == 1 and changed != tags[0][0])
    return raw[:before] + changed + raw[after:]
