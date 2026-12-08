"""Read reference simulator profiles from the exact externally supplied author workbook."""
from dataclasses import dataclass
from hashlib import sha256
import math
import re
import xml.etree.ElementTree as ET

from gim_sealed_reference import require, unique, verify_document
from private_osp_runtime import verified_file

TABLE_BYTES = 40960
TABLE_SHA256 = "305577c76510cc423135c09a81b79188bbf70d62b007b30b7a33df590e6f945e"
HEADERS = ("Container Path","Parameter Name","Value","Units")
SELECTOR = {"Healthy":0,"T1DM":1}
CHANGES = {"Healthy":3,"T1DM":23}
OVERLAY_PINS = {
    "Healthy":"283836e4a3122f7bacec65e07d9894c46f17009de7077fe39dd303aa46ae86ea",
    "T1DM":"a1cf8fa3ae09da29a5bfd32fcef28dbfcdbc5a2b0f9d2a8abc7d584a4133ecfa",
}
PATTERN = re.compile(rb'<P(?=\s)[^>]*>')
ID = re.compile(rb'\bid="([0-9]+)"')


@dataclass(frozen=True)
class Field:
    container: str
    parameter: str
    value: float
    unit: str


def rows_for(rows,label):
    require(label in SELECTOR and len(rows)==38 and tuple(rows[0])==HEADERS)
    parsed=[]
    seen=set()
    for row in rows[1:]:
        require(len(row)==4)
        container,parameter,value,unit=row
        require(all(type(s) is str and len(s)<=160 and "\x00" not in s
                    for s in (container,parameter,unit)))
        require(container and parameter and all(part and part!="*" for part in container.split("|"))
                and "|" not in parameter and parameter!="*")
        key=(container,parameter)
        require(key not in seen and type(value) is float and math.isfinite(value))
        seen.add(key)
        parsed.append(Field(container,parameter,value,unit))
    require(sum(f.container=="Organism" and f.parameter=="TypeDM" and f.unit==""
                and f.value==SELECTOR[label] for f in parsed)==1)
    return tuple(parsed)


def workbook_reader():
    # Keep optional dependencies lazy: pure input-contract checks must
    # remain usable without a workbook reader or a native provider.
    import xlrd
    require(getattr(xlrd, "__version__", None) == "2.0.1")
    return xlrd


def workbook_reader_probe():
    import sys
    try:
        workbook_reader()
    except (ImportError, OSError, ValueError):
        sys.stderr.write("pinned-gim-workbook-reader-unavailable\n")
        raise SystemExit(2)
    sys.stdout.write("simumonde-gim-workbook-reader-v1\txlrd\t2.0.1\tno-model-executed\n")


def read_tables(path,profile):
    require(profile in SELECTOR)
    with verified_file(path,TABLE_BYTES,TABLE_SHA256) as verified:
        raw=verified.read(TABLE_BYTES+1)
    require(len(raw)==TABLE_BYTES)
    book=workbook_reader().open_workbook(file_contents=raw,on_demand=True)
    require(book.sheet_names()==["Global","Healthy","T1DM"])
    glob=book.sheet_by_name("Global")
    require(glob.nrows==1 and glob.ncols==4 and tuple(glob.row_values(0))==HEADERS)
    sheet=book.sheet_by_name(profile)
    require(sheet.nrows==38 and sheet.ncols==4)
    require(all(tuple(sheet.cell_type(i,j) for j in range(4)) in ((1,1,2,0),(1,1,2,1))
                for i in range(1,sheet.nrows)))
    return rows_for([sheet.row_values(i) for i in range(sheet.nrows)],profile)


def bind(rows,xml,profile):
    require(len(rows)==37 and profile in SELECTOR)
    values=unique(xml.findall("{*}ParameterList/{*}P"))
    bound={}
    for f in rows:
        path="GIM_Healthy|"+f.container+"|"+f.parameter
        matches=[(k,v) for k,v in values.items() if v.get("path")==path]
        require(len(matches)==1)
        k,p=matches[0]
        require(k not in bound and not any("formula" in name.lower() for name in p.attrib)
                and p.get("value") is not None and (p.get("unit") or "")==f.unit)
        raw=float(p.get("value"))
        require(math.isfinite(raw))
        bound[k]=(raw,f.value)
    require("12594" in bound and bound["12594"]==(2.0,float(SELECTOR[profile])))
    return bound


def overlay(stock,path,profile):
    verify_document(stock,False)
    wanted=bind(read_tables(path,profile),ET.fromstring(stock),profile)
    changed={k:new for k,(old,new) in wanted.items() if old!=new}
    require(len(changed)==CHANGES[profile])
    seen=set()
    def change(m):
        tag=m[0]
        key=ID.search(tag)
        if key is None:
            return tag
        k=key[1].decode("ascii")
        if k not in changed:
            return tag
        require(k not in seen and b"formulaId=" not in tag)
        seen.add(k)
        derived,n=re.subn(rb'\bvalue="[^"]+"',b'value="'+format(changed[k],".17g").encode()+b'"',tag)
        require(n==1)
        return derived
    out=PATTERN.sub(change,stock)
    require(seen==set(changed) and sha256(out).hexdigest()==OVERLAY_PINS[profile])
    observed=unique(ET.fromstring(out).findall("{*}ParameterList/{*}P"))
    require(all(float(observed[k].get("value"))==v for k,(_,v) in wanted.items()))
    return out,{"matched_literals":len(wanted),"changed_literals":len(changed),"model_type_selector":SELECTOR[profile]}
