#!/usr/bin/env python3
"""Seal or verify a bounded complete local model bundle; no model is executed."""
import argparse
import os
from pathlib import Path
import struct
import sys
import tempfile
import xml.etree.ElementTree as ET

import audit_local_cellml_bundle as audit

MAGIC = b"SMLCLB01"
MAX_SNAPSHOT = audit.MAX_BUNDLE + audit.MAX_FILES * 4 + 128
SCHEMA = "simumonde-local-cellml-bundle-snapshot-v1"
require = audit.require


def encode(report, captured):
    # The independent pins give the sorted names; no second filename table.
    # This leaves no way for the result to carry a different path spelling.
    fields = [MAGIC, bytes.fromhex(report["declared_pins_sha256"]), struct.pack("<I", len(captured))]
    for name in sorted(captured):
        raw = captured[name]
        fields.extend((struct.pack("<I", len(raw)), raw))
    result = b"".join(fields)
    require(len(result) <= MAX_SNAPSHOT, "sealed snapshot outside bound")
    return result


def decode(raw, expected_sha, pin_raw):
    require(audit.SHA256.fullmatch(expected_sha) and audit.digest(raw) == expected_sha
            and 44 < len(raw) <= MAX_SNAPSHOT and raw.startswith(MAGIC)
            and raw[8:40].hex() == audit.digest(pin_raw), "snapshot or independent manifest pin did not verify")
    first, pins = audit.pins_from(pin_raw)
    require(struct.unpack_from("<I", raw, 40)[0] == len(pins), "snapshot entry count differs")
    captured, graph, offset, total = {}, {}, 44, 0
    for name, hexdigest in sorted(pins.items()):
        require(len(raw) - offset >= 4, "snapshot truncated before file length")
        size = struct.unpack_from("<I", raw, offset)[0]
        offset += 4
        require(0 < size <= min(audit.MAX_FILE, len(raw) - offset), "snapshot file length outside bound")
        total += size
        require(total <= audit.MAX_BUNDLE, "snapshot payload exceeds bound")
        data = raw[offset:offset + size]
        offset += size
        require(audit.digest(data) == hexdigest, "individual model pin did not verify")
        captured[name], graph[name] = data, audit.import_links(data)
    require(offset == len(raw), "snapshot contains unexpected bytes")
    return audit.report_for(pin_raw, first, graph, total), captured


def write_new(path, raw):
    # Use a no-clobber publication in an explicit private local directory.
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False, prefix=".simumonde-cellml-") as sink:
        name = Path(sink.name)
        try:
            sink.write(raw)
            sink.flush()
            os.fsync(sink.fileno())
            sink.close()
            os.link(name, path)
        finally:
            sink.close()
            name.unlink(missing_ok=True)


class QuietParser(argparse.ArgumentParser):
    def error(self, _message):
        self.exit(2, "CellML snapshot refused: invalid arguments\n")


def main():
    parser = QuietParser(description=__doc__)
    parser.add_argument("source", type=Path, help="exact source directory or sealed snapshot")
    parser.add_argument("--pins", type=Path, required=True)
    ops = parser.add_mutually_exclusive_group(required=True)
    ops.add_argument("--seal-to", type=Path)
    ops.add_argument("--verify-sha256")
    args = parser.parse_args()
    try:
        if args.seal_to is not None:
            result, captured = audit.inspect(args.source, args.pins)
            raw = encode(result, captured)
            write_new(args.seal_to, raw)
        else:
            raw, _ = audit.read_bounded(args.source, MAX_SNAPSHOT)
            pin_raw, identity = audit.read_bounded(args.pins, audit.MAX_PIN)
            require(audit.file_identity(args.pins.lstat()) == identity, "pins changed during verification")
            result, _ = decode(raw, args.verify_sha256, pin_raw)
        answer = {"schema": SCHEMA, "scope": "private-exact-local-import-closure-only",
                  "snapshot_sha256": audit.digest(raw), "audit": result,
                  "new_file_published": args.seal_to is not None}
    except (OSError, ValueError, TypeError, RecursionError, ET.ParseError):
        parser.exit(2, "cannot seal or verify an exact local CellML snapshot\n")
    sys.stdout.buffer.write(audit.json_bytes(answer))


if __name__ == "__main__":
    main()
