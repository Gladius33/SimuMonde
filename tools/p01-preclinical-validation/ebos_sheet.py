"""Read the pinned public mouse control workbook without executing spreadsheet content."""
import hashlib
import io
import re
import xml.etree.ElementTree as ET
import zipfile

SHA256 = "7a62e35bd0b588208962b4b959de9cd521a491bf1b11f4c54cabaa4b9c1fa070"
DOI = "10.5281/zenodo.10607753"
MAX_FILE = 200_000
NS = "{http://schemas.openxmlformats.org/spreadsheetml/2006/main}"
DAY_MARKERS = ("Days Post-Implatation", "Days Post-Implantation")
SELECTED = (1, 2, 11, *range(12, 37))


def column(address):
    match = re.fullmatch(r"([A-Z]{1,3})[1-9][0-9]{0,4}", address)
    if not match:
        raise ValueError("invalid cell address")
    n = 0
    for ch in match[1]:
        n = n*26 + (ord(ch) - ord("A") + 1)
    return n


def get_root(archive, name, maximum):
    if archive.namelist().count(name) != 1 or archive.getinfo(name).file_size > maximum:
        raise ValueError("invalid pinned workbook member")
    return ET.fromstring(archive.read(name))


def decode(cell, strings):
    value = cell.findtext(NS + "v")
    if cell.find(NS + "f") is not None:
        raise ValueError("formula in selected measurement")
    if value is None:
        return None
    kind = cell.get("t", "n")
    if kind == "s":
        i = int(value)
        if not 0 <= i < len(strings):
            raise ValueError("invalid shared string index")
        return strings[i]
    if kind == "n":
        return int(value) if re.fullmatch(r"[+-]?[0-9]+", value) else float(value)
    raise ValueError("unexpected control-cell type")


def read_controls(path):
    with path.open("rb") as f:
        data = f.read(MAX_FILE + 1)
    if len(data) > MAX_FILE or hashlib.sha256(data).hexdigest() != SHA256:
        raise ValueError("input does not match the pinned public mouse workbook revision")
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        root = get_root(archive, "xl/sharedStrings.xml", 20_000)
        strings = ["".join(el.text or "" for el in si.iter(NS + "t"))
                   for si in root.findall(NS + "si")]
        rows = get_root(archive, "xl/worksheets/sheet1.xml", 800_000).find(NS + "sheetData")
        if rows is None:
            raise ValueError("missing sheet rows")
        selected = []
        volume_header_seen = False
        for row in rows.findall(NS + "row"):
            cells = {}
            for cell in row.findall(NS + "c"):
                i = column(cell.get("r", ""))
                if i in SELECTED and i not in cells:
                    cells[i] = cell
                elif i in cells:
                    raise ValueError("duplicate selected column")
            idx = int(row.get("r", "0"))
            if idx == 3:
                volume_header_seen = 12 in cells and decode(cells[12], strings) == "Tumor volume (mm3)"
            if idx < 4 or 2 not in cells:
                continue
            group = decode(cells[2], strings)
            if group not in (*DAY_MARKERS, "Vehicle"):
                continue
            selected.append(tuple(decode(cells[i], strings) if i in cells else None
                                  for i in SELECTED))
        if not volume_header_seen or len(selected) != 74:
            raise ValueError("unexpected workbook coverage or units")
        return selected
