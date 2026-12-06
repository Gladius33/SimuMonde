"""Read only the fixed MultiCellDS summaries and numeric matrices, not free-form models."""
import math
import struct
import xml.etree.ElementTree as ET

from fixture_runtime import DATES, FILE_LIMIT, read_regular, require, sha

XML_LIMIT=128*1024
MESH=10000


def mat_columns(raw, name, rows, mincols, maxcols):
    """The pinned writer uses the real little-endian numeric MAT v4 subset."""
    require(isinstance(raw,bytes) and 20<len(raw)<=FILE_LIMIT,"invalid fixture matrix size")
    kind,height,width,imag,namelen=struct.unpack_from("<5i",raw)
    wanted=name.encode("ascii")
    require(kind==0 and imag==0 and height==rows and mincols<=width<=maxcols
            and namelen==len(wanted) and raw[20:20+namelen]==wanted
            and len(raw)==20+namelen+8*height*width,"unknown or incomplete native matrix")
    return struct.iter_unpack(f"<{rows}d",memoryview(raw)[20+namelen:])


def validate_xml(raw, stem, elapsed):
    require(0<len(raw)<=XML_LIMIT and b"<!DOCTYPE" not in raw and b"<!ENTITY" not in raw,
            "unsupported native XML response")
    root=ET.fromstring(raw)
    require(root.tag=="MultiCellDS" and root.get("version")=="2" and root.get("type")=="snapshot/simulation"
            and root.findtext("./metadata/software/name")=="PhysiCell"
            and root.findtext("./metadata/software/version")=="1.14.2","unknown output identity")
    clock=root.findall("./metadata/current_time")
    require(len(clock)==1 and clock[0].get("units")=="min" and float(clock[0].text)==elapsed,
            "unmatched simulated time")
    observed=root.findall(".//simplified_data")
    require(len(observed)==1 and observed[0].get("source")=="PhysiCell"
            and observed[0].findtext("./filename")==stem+"_cells.mat","unexpected native cell matrix reference")
    # Ignore all other metadata (wall clock, paths and author contact are not exported).
    wanted={"ID":("0","1"),"position":("1","3"),"total_volume":("4","1"),
            "cell_type":("5","1"),"dead":("26","1")}
    labels={}
    for node in observed[0].findall("./labels/label"):
        if node.text in wanted:
            require(node.text not in labels,"duplicate projected native field label")
            labels[node.text]=(node.get("index"),node.get("size"))
    require(labels==wanted,"the fixed producer moved a projected native field")
    refs=[node.text for node in root.findall(".//filename")]
    require(refs.count(stem+"_microenvironment0.mat")==1,"missing fixed microenvironment matrix reference")


def summarize(raw_xml,cells,mesh,stem,elapsed):
    validate_xml(raw_xml,stem,elapsed)
    ids=set()
    dead=0
    count=0
    for row in mat_columns(cells,"cells",87,1,4096):
        require(all(map(math.isfinite,row)),"nonfinite simulated cell")
        tag,x,y,z,volume,kind=row[:6]
        require(tag.is_integer() and 0<=tag<1000000 and tag not in ids
                and all(abs(axis)<=1000. for axis in (x,y)) and z==0. and 0.<volume<=1e7
                and kind==0. and row[26] in (0.,1.),"unexpected fixed-cell observation")
        ids.add(tag)
        dead+=int(row[26])
        count+=1
    lattice = {float(x) for x in range(-990,991,20)}
    occupied=set()
    field=[]
    for x,y,z,volume,value in mat_columns(mesh,"multiscale_microenvironment",5,MESH,MESH):
        require(math.isfinite(value) and 0.<=value<=1000. and z==0.
                and abs(volume-8000.)<=1e-8 and x in lattice and y in lattice and (x,y) not in occupied,
                "unexpected fixed-mesh observation")
        occupied.add((x,y))
        field.append(value)
    require(len(occupied)==MESH,"incomplete fixed lattice")
    return {"elapsed_simulation_minutes":elapsed,"total_agents":count,"dead_agents":dead,"live_agents":count-dead,
            "mesh_columns":len(field),"native_oxygen_scalar_min":min(field),"native_oxygen_scalar_max":max(field),
            "oxygen_scalar_unit":"fixture-native-no-medical-interpretation",
            "cell_matrix_sha256":sha(cells),"field_matrix_sha256":sha(mesh)}


def observe_directory(path, dates=DATES):
    require(isinstance(dates,tuple) and 2<=len(dates)<=4 and dates==tuple(range(0,len(dates)*60,60)),
            "unsupported native snapshot horizon")
    result=[]
    for index,elapsed in enumerate(dates):
        stem=f"output{index:08d}"
        result.append(summarize(read_regular(path/(stem+".xml"),XML_LIMIT),
                                read_regular(path/(stem+"_cells.mat"),FILE_LIMIT),
                                read_regular(path/(stem+"_microenvironment0.mat"),FILE_LIMIT),stem,elapsed))
    return result
