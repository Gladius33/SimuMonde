#!/usr/bin/env python3
"""Verify the import closure of a pinned local CellML bundle without running a solver."""

import argparse
import hashlib
import itertools
import json
import os
from pathlib import Path
import re
import stat
import sys
import xml.etree.ElementTree as ET

PIN_SCHEMA = "simumonde-local-cellml-bundle-pins-v1"
AUDIT_SCHEMA = "simumonde-local-cellml-import-audit-v1"
FILE_NAME = re.compile(r"[A-Za-z][A-Za-z0-9_-]{0,62}\.cellml")
SHA256 = re.compile(r"[a-f0-9]{64}")
VERSIONS = {f"{{http://www.cellml.org/cellml/{v}#}}" for v in ("1.1", "2.0")}
HREF = "{http://www.w3.org/1999/xlink}href"
XML_BASE = "{http://www.w3.org/XML/1998/namespace}base"
XINCLUDE = "{http://www.w3.org/2001/XInclude}"
MAX_PIN = 8192
MAX_FILE = 256 * 1024
MAX_BUNDLE = 2 * 1024 * 1024
MAX_FILES = 32
MAX_XML_NODES = 12000


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def json_bytes(record):
    return (json.dumps(record, sort_keys=True, ensure_ascii=True,
                       allow_nan=False, separators=(",", ":")) + "\n").encode("ascii")


def unique_object(pairs):
    record = {}
    for key, value in pairs:
        require(key not in record, "duplicate JSON key")
        record[key] = value
    return record


def nonstandard_constant(_token):
    raise ValueError("nonfinite JSON value")


def file_identity(info):
    change = info.st_ctime_ns
    if os.name == "nt":
        # Path stat and descriptor stat can differ in Windows change-time
        # semantics. Compare the shared creation time across APIs.
        change = getattr(info, "st_birthtime_ns", change)
    return (info.st_dev, info.st_ino, info.st_size, info.st_mtime_ns, change)


def redirected(info):
    return bool(getattr(info, "st_file_attributes", 0) & getattr(stat, "FILE_ATTRIBUTE_REPARSE_POINT", 0))


def read_bounded(path, limit):
    def plain(info):
        return stat.S_ISREG(info.st_mode) and not redirected(info)

    before = path.lstat()
    require(plain(before) and 0 < before.st_size <= limit, "expected a bounded physical file")
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0) | getattr(os, "O_BINARY", 0)
    with os.fdopen(os.open(path, flags), "rb") as stream:
        opened = os.fstat(stream.fileno())
        require(plain(opened) and file_identity(before) == file_identity(opened), "file changed before reading")
        raw = stream.read(limit + 1)
        after = os.fstat(stream.fileno())
        require(plain(after) and len(raw) == before.st_size and file_identity(after) == file_identity(opened)
                and after.st_ctime_ns == opened.st_ctime_ns, "file changed during reading")
    return raw, file_identity(before)


def pins_from(raw):
    data = json.loads(raw.decode("utf-8"), object_pairs_hook=unique_object,
                      parse_constant=nonstandard_constant)
    require(type(data) is dict and set(data) == {"schema", "root", "sha256"}
            and data["schema"] == PIN_SCHEMA, "unexpected manifest schema")
    keys, first = data["sha256"], data["root"]
    require(type(keys) is dict and 1 <= len(keys) <= MAX_FILES and type(first) is str
            and first in keys, "missing or excessive pinned model files")
    require(all(FILE_NAME.fullmatch(name) and type(pin) is str and SHA256.fullmatch(pin)
                for name, pin in keys.items()), "bad model name or digest")
    require(len({name.lower() for name in keys}) == len(keys), "model names collide across platforms")
    return first, keys


def import_links(raw):
    # This examines XML structure only. It never interprets values, equations
    # or substitutions, follows URLs, or accepts an entity declaration.
    view = raw.decode("utf-8")
    upper = view.upper()
    require("\0" not in view and "<!DOCTYPE" not in upper and "<!ENTITY" not in upper,
            "XML declarations or alternate encoding are outside the profile")
    # Pass Unicode through a UTF-8 encoding only, regardless of an XML header.
    # This prevents byte-level checking and the parser disagreeing on encoding.
    declaration = re.match(r"^\ufeff?<\?xml\s+([^?]{1,250})\?>", view)
    if declaration:
        encoding = re.search(r"encoding\s*=\s*(['\"])([^'\"]+)\1", declaration[1], re.I)
        require(not encoding or encoding[2].lower() == "utf-8", "CellML input must be UTF-8")
    require(not view.lstrip("\ufeff").startswith("<?xml") or declaration is not None, "malformed XML declaration")
    model = ET.fromstring(view)
    ns = next((ns for ns in VERSIONS if model.tag == ns + "model"), None)
    require(ns is not None, "unsupported CellML document version")
    imports = {child for child in model if child.tag == ns + "import"}
    targets = set()
    for i, element in enumerate(model.iter(), 1):
        require(i <= MAX_XML_NODES and XML_BASE not in element.attrib
                and not element.tag.startswith(XINCLUDE), "XML extension or tree size outside profile")
        if element in imports:
            name = element.attrib.get(HREF, "")
            require(FILE_NAME.fullmatch(name), "CellML imports must name a sibling with no URI or path")
            targets.add(name)
        else:
            require(HREF not in element.attrib and element.tag != ns + "import",
                    "unexpected link or nested import")
    return sorted(targets)


def import_order(first, graph):
    visited, stack, order = set(), set(), []

    def walk(name):
        require(name in graph, "missing pinned import")
        require(name not in stack, "cyclic local CellML imports")
        if name in visited:
            return
        stack.add(name)
        for link in graph[name]:
            walk(link)
        stack.remove(name)
        visited.add(name)
        order.append(name)

    walk(first)
    require(visited == set(graph), "unreachable pinned files are not included in this profile")
    return order


def bounded_names(bundle):
    return {entry.name for entry in itertools.islice(bundle.iterdir(), MAX_FILES + 1)}


def inspect(bundle, pinfile):
    pin_raw, pin_identity = read_bounded(pinfile, MAX_PIN)
    require(file_identity(pinfile.lstat()) == pin_identity, "manifest changed during read")
    first, pins = pins_from(pin_raw)
    directory = bundle.lstat()
    require(stat.S_ISDIR(directory.st_mode) and not redirected(directory),
            "a physical local directory is required")
    require(bounded_names(bundle) == set(pins), "pinned and observed bundle entries differ")
    captured, identities, graph = {}, {}, {}
    total = 0
    for name in sorted(pins):
        payload, identity = read_bounded(bundle / name, MAX_FILE)
        total += len(payload)
        require(total <= MAX_BUNDLE and digest(payload) == pins[name], "bundle digest or size did not verify")
        captured[name], identities[name], graph[name] = payload, identity, import_links(payload)
    require(bounded_names(bundle) == set(pins)
            and file_identity(bundle.lstat()) == file_identity(directory)
            and all(file_identity((bundle / name).lstat()) == identity for name, identity in identities.items()),
            "local model tree changed during read")
    return report_for(pin_raw, first, graph, total), captured


def report_for(pin_raw, first, graph, total):
    order = import_order(first, graph)
    return {
        "schema": AUDIT_SCHEMA,
        "scope": "exact-local-import-closure-only",
        "entry": first,
        "declared_pins_sha256": digest(pin_raw),
        "dependency_first": order,
        "imports": graph,
        "payload_bytes": total,
        "solver_started": False,
        "equations_validated": False,
        "distribution_authorized": False,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("bundle", type=Path)
    parser.add_argument("--pins", type=Path, required=True)
    args = parser.parse_args()
    try:
        intention, _ = inspect(args.bundle, args.pins)
        result = json_bytes(intention)
    except (OSError, ValueError, TypeError, RecursionError, ET.ParseError):
        parser.exit(2, "cannot audit an exact local CellML import closure\n")
    sys.stdout.buffer.write(result)



CLOCK_MATH = "{http://www.w3.org/1998/Math/MathML}"
CLOCK_ROOTS = {
    "{http://www.cellml.org/cellml/1.0#}model",
    "{http://www.cellml.org/cellml/1.1#}model",
    "{http://www.cellml.org/cellml/2.0#}model",
}
CLOCK_IDENT = re.compile(r"[A-Za-z][A-Za-z0-9_]{0,47}")


def verify_implicit_seconds(files):
    """Check every differential independent variable in the sealed import closure."""
    require(bool(files),"missing sealed model closure")
    derivatives=0
    for raw in files.values():
        model=ET.fromstring(raw.decode("utf-8"))
        require(model.tag in CLOCK_ROOTS,"reviewed clock needs a CellML model")
        ns=model.tag.rsplit("}",1)[0]+"}"
        require(not any(item.attrib.get("name")=="second" for item in model.iter(ns+"units")),
                "reviewed clock cannot shadow the built-in second")
        accepted=set()
        for comp in model.findall(ns+"component"):
            for expr in comp.iter(CLOCK_MATH+"apply"):
                fields=list(expr)
                if not fields or fields[0].tag!=CLOCK_MATH+"diff":
                    continue
                binder=expr.findall(CLOCK_MATH+"bvar")
                require(len(binder)==1 and len(binder[0])==1 and binder[0][0].tag==CLOCK_MATH+"ci",
                        "reviewed clock is not one directly declared independent variable")
                key=(binder[0][0].text or "").strip()
                require(CLOCK_IDENT.fullmatch(key) is not None,"invalid reviewed clock variable name")
                selected=[v for v in comp.findall(ns+"variable") if v.attrib.get("name")==key]
                require(len(selected)==1 and selected[0].attrib.get("units")=="second",
                        "implicit physical clock requires the built-in second")
                accepted.add(fields[0])
        require(accepted==set(model.iter(CLOCK_MATH+"diff")),
                "unverified differential clock in sealed model closure")
        derivatives+=len(accepted)
    require(derivatives>0,"reviewed model has no verified differential clock")

if __name__ == "__main__":
    main()
