#!/usr/bin/env python3
"""Emit or verify the bounded CycloneDX byte inventory for a pinned standalone P01 kit."""

import argparse
import hashlib
import hmac
import json
from pathlib import Path
import runpy
import sys
import tarfile
import zipfile

from p01_recipient_inventory import SCRIPTS, inspect


BOM_SCHEMA = "https://cyclonedx.org/schema/bom-1.6.schema.json"
SUBJECT = "simumonde-p01-standalone"


def property_value(key, value):
    return {"name": "simumonde:p01:" + key, "value": str(value)}


def digest_sha256(pin):
    return [{"alg": "SHA-256", "content": pin}]


def encode(document):
    return (json.dumps(document, sort_keys=True, separators=(",", ":"), ensure_ascii=True) + "\n").encode("ascii")


def bom(inventory):
    """Describe packaged bytes only, without inferring licenses or runtime dependencies."""
    components = []
    for layer, key in (("kit", "kit_members"), ("runtime", "runtime_members")):
        for name, info in sorted(inventory[key].items()):
            components.append({"type": "file", "name": name, "bom-ref": f"{layer}:{name}",
                               "hashes": digest_sha256(info["sha256"]),
                               "properties": [property_value("archive-layer", layer),
                                              property_value("size-bytes", info["size_bytes"])]})
    fields = [property_value("target", inventory["target"]),
              property_value("compiler-label", inventory["compiler"]),
              property_value("evidence-scope", "exact-packaged-files-only"),
              property_value("permissions", "not-a-license-or-distribution-approval"),
              property_value("native-platform-libs", "not-scanned-and-not-asserted"),
              property_value("loaded-content", "none")]
    subject = {"type": "application", "name": SUBJECT, "bom-ref": SUBJECT,
               "version": inventory["revision"], "hashes": digest_sha256(inventory["kit_sha256"]),
               "properties": fields}
    return {"$schema": BOM_SCHEMA, "bomFormat": "CycloneDX", "specVersion": "1.6", "version": 1,
            "metadata": {"component": subject}, "components": components,
            "compositions": [{"aggregate": "incomplete", "assemblies": [SUBJECT]}]}


def compare_bom(inventory, path):
    """Match a supplied BOM against the same verified in-memory inventory."""
    reader = runpy.run_path(str(SCRIPTS / "install-p01-runtime.py"))
    stored = reader["read_regular"](path, 65536)
    reader["require"](hmac.compare_digest(stored, encode(bom(inventory))),
                      "BOM does not match the two pinned archive layers")
    return hashlib.sha256(stored).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("kit", type=Path)
    parser.add_argument("--kit-sha256", required=True)
    parser.add_argument("--expect-revision", required=True)
    parser.add_argument("--expect-target", required=True)
    parser.add_argument("--verify-bom", type=Path, help="compare trusted package bytes to an existing BOM")
    args = parser.parse_args()
    try:
        inventory = inspect(args.kit, args.kit_sha256, args.expect_revision, args.expect_target)
        if args.verify_bom is None:
            canonical = encode(bom(inventory))
        else:
            canonical = encode({"schema": "simumonde-p01-kit-bom-verified-v1",
                                "bom_sha256": compare_bom(inventory, args.verify_bom),
                                "kit_sha256": args.kit_sha256,
                                "target": inventory["target"], "revision": inventory["revision"],
                                "packaged_file_count": len(inventory["kit_members"]) + len(inventory["runtime_members"]),
                                "composition": "incomplete", "executed": False, "distribution_authorized": False})
        sys.stdout.buffer.write(canonical)
    except (OSError, ValueError, TypeError, KeyError, RecursionError, tarfile.TarError, zipfile.BadZipFile) as error:
        parser.exit(2, f"P01 kit BOM refused: {error}\n")


if __name__ == "__main__":
    main()
