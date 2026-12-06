"""Static GNU ELF version-namespace checks for a private Linux P01 compatibility run."""
from dataclasses import dataclass
import re

NAME = r"[A-Za-z0-9][A-Za-z0-9_.+-]{0,80}"
VERSION = r"[A-Za-z0-9_.+-]{1,80}"
FILE_LINE = re.compile(rf"\s+[0-9a-fx]+:\s+Version: 1\s+File: ({NAME})\s+Cnt: ([0-9]+)\s*")
NEED_LINE = re.compile(rf"\s+[0-9a-fx]+:\s+Name: ({VERSION})\s+Flags: [A-Za-z0-9_]+\s+Version: [0-9]+\s*")
DEF_LINE = re.compile(rf"\s+[0-9a-fx]+:\s+Rev: 1\s+Flags: [A-Za-z0-9_]+\s+Index: [0-9]+\s+Cnt: [0-9]+\s+Name: ({VERSION})\s*")
NEEDED = re.compile(rf"\s+0x[0-9a-f]+\s+\(NEEDED\)\s+Shared library: \[({NAME})\]\s*")
SONAME = re.compile(rf"\s+0x[0-9a-f]+\s+\(SONAME\)\s+Library soname: \[({NAME})\]\s*")
HEADER = re.compile(r"\s*(Class|Data|Machine|Type):\s+(.+?)\s*")
EXPECTED_LOADER = "ld-linux-x86-64.so.2"
RENDER_LIMIT = 1024 * 1024


def require(ok, message):
    if not ok:
        raise ValueError(message)


@dataclass(frozen=True)
class ObjectVersions:
    soname: str | None
    needed: tuple
    versions_required: dict
    versions_defined: frozenset


def parse(header, dynamic, versions):
    """Match readelf's wide, C-locale reports, never load the inspected object."""
    for part in (header,dynamic,versions):
        require(isinstance(part,str) and part.isascii() and 0<len(part)<=RENDER_LIMIT,
                "invalid ELF inspection text")
    fields={}
    for line in header.splitlines():
        found=HEADER.fullmatch(line)
        if found:
            key,value=found.groups()
            require(key not in fields,"duplicate ELF header field")
            fields[key]=value
    require(fields.get("Class")=="ELF64" and fields.get("Data")=="2's complement, little endian"
            and fields.get("Machine")=="Advanced Micro Devices X86-64"
            and fields.get("Type","").split(" ",1)[0] in ("DYN","EXEC"), "not a supported x86-64 GNU ELF object")

    soname=None
    needed=[]
    for line in dynamic.splitlines():
        require(not re.search(r"\((?:RPATH|RUNPATH|AUDIT|DEPAUDIT|FILTER|AUXILIARY)\)",line),
                "runtime search policy is not fixed by the operator directory")
        if "(NEEDED)" in line:
            found=NEEDED.fullmatch(line)
            require(found is not None and found[1] not in needed,"unexpected or duplicate dependency")
            needed.append(found[1])
        if "(SONAME)" in line:
            found=SONAME.fullmatch(line)
            require(found is not None and soname is None,"invalid shared object name")
            soname=found[1]

    mode=None
    active=None
    declared={}
    required_versions={}
    definitions=set()
    for line in versions.splitlines():
        if line.startswith("Version "):
            if line.startswith("Version needs section "):
                mode="needs"
            elif line.startswith("Version definition section "):
                mode="defines"
            else:
                mode=None
            continue
        if mode=="needs":
            if " File: " in line:
                found=FILE_LINE.fullmatch(line)
                require(found is not None and found[1] not in declared,
                        "malformed or duplicate version dependency")
                active=found[1]
                declared[active]=int(found[2])
                required_versions[active]=set()
            elif "Name:" in line:
                found=NEED_LINE.fullmatch(line)
                require(found is not None and active is not None and found[1] not in required_versions[active],
                        "malformed or duplicate version requirement")
                required_versions[active].add(found[1])
        if mode=="defines" and " Name: " in line:
            found=DEF_LINE.fullmatch(line)
            require(found is not None and found[1] not in definitions,"malformed or duplicate version definition")
            definitions.add(found[1])
    require(all(v==len(required_versions[k]) and v>0 for k,v in declared.items()),
            "incomplete version requirement list")
    return ObjectVersions(soname,tuple(needed),
                          {k:frozenset(v) for k,v in required_versions.items()},frozenset(definitions))


def check_closure(targets, libraries):
    """Check all named required namespaces; this does not establish symbol-level or OS compatibility."""
    require(EXPECTED_LOADER in libraries and len(libraries)<=12,"missing or oversized loader set")
    require(all(name==obj.soname for name,obj in libraries.items()),"library filenames must bind their actual sonames")
    report={}
    for name,obj in {**libraries,**targets}.items():
        deps=set(obj.needed)|set(obj.versions_required)
        require(deps<=set(libraries),"a required object is missing from the isolated library closure")
        missing={lib:sorted(needed-libraries[lib].versions_defined)
                 for lib,needed in obj.versions_required.items() if not needed<=libraries[lib].versions_defined}
        require(not missing,"the isolated library closure lacks a required version namespace")
        report[name]={"dependencies":sorted(deps),"required_version_namespaces":sum(map(len,obj.versions_required.values()))}
    return report
