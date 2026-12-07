#!/usr/bin/env python3
"""Check a verified bundle with one explicitly pinned local native parser, without a solver."""
import argparse
import io
import json
from pathlib import Path
import platform
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
import zipfile

import audit_local_cellml_bundle as audit
import seal_local_cellml_bundle as seal

WHEEL_SHA256 = "0f1162c2137a1a86a0de6dcb562d9cd0b0ad75a6fe6f5cd2170560fe0d3e275e"
MAX_WHEEL = 25 * 1024 * 1024
RELEASE = "1.20261113.0"
PARSER = r"""
import json
import sys
sys.path.insert(0,sys.argv[1])
import libopencor as co
if co.__version__ != "1.20261113.0" or co.libcellml_version_string() != "0.7.2":
    raise ValueError("unexpected native parser identity")
model = co.File(sys.argv[2])
print(json.dumps({"errors":model.error_count,"warnings":model.warning_count},separators=(",",":")))
"""
require = audit.require


def checked_result(raw, returncode):
    require(returncode == 0 and 1 <= len(raw) <= 256, "native parser output absent or excessive")
    value = json.loads(raw.decode("ascii"), object_pairs_hook=audit.unique_object,
                       parse_constant=audit.nonstandard_constant)
    require(type(value) is dict and set(value) == {"errors", "warnings"}
            and all(type(n) is int and 0 <= n <= 20000 for n in value.values()), "native parser result malformed")
    return value


def preflight(snapshot, pinfile, expected_sha, wheel):
    raw, _ = audit.read_bounded(snapshot, seal.MAX_SNAPSHOT)
    pin_raw, identity = audit.read_bounded(pinfile, audit.MAX_PIN)
    require(audit.file_identity(pinfile.lstat()) == identity, "pins changed during verification")
    record, payloads = seal.decode(raw, expected_sha, pin_raw)
    require(platform.system() == "Linux" and platform.machine() == "x86_64" and sys.version_info[:2] == (3, 12),
            "this reviewed parser artifact is Linux x86_64 for Python 3.12")
    # Read the authenticated vendor wheel once. Only the exact published bytes
    # are extracted; no environment package discovery or downloads take place.
    vendor, _ = audit.read_bounded(wheel, MAX_WHEEL)
    require(audit.digest(vendor) == WHEEL_SHA256, "wrong local native parser artifact")
    with tempfile.TemporaryDirectory(prefix="simumonde-cellml-preflight-") as directory:
        root = Path(directory)
        local, packages = root / "models", root / "vendor"
        local.mkdir()
        with zipfile.ZipFile(io.BytesIO(vendor)) as z:
            z.extractall(packages)
        # Reconstruct only the audited import closure in a fresh directory.
        for name, payload in payloads.items():
            (local / name).write_bytes(payload)
        done = subprocess.run([sys.executable, "-I", "-B", "-c", PARSER, str(packages),
                               str(local / record["entry"])], cwd=root,
                              env={"HOME":str(root),"LC_ALL":"C","PATH":"/does-not-exist"},
                              capture_output=True, check=False, timeout=30)
        counts = checked_result(done.stdout, done.returncode)
    return {
        "schema": "simumonde-native-cellml-parser-receipt-v1",
        "scope": "native-parser-only-no-solver",
        "snapshot_sha256": expected_sha,
        "declared_pins_sha256": record["declared_pins_sha256"],
        "parser": {"libopencor": RELEASE,"libcellml": "0.7.2","wheel_sha256": WHEEL_SHA256},
        "status": "refused" if counts["errors"] else ("warnings" if counts["warnings"] else "accepted"),
        "findings": counts,
        "solver_started": False,
        "model_dynamics_validated": False,
        "distribution_authorized": False,
    }


def main():
    parser = seal.QuietParser(description=__doc__)
    parser.add_argument("snapshot", type=Path)
    parser.add_argument("--pins", type=Path, required=True)
    parser.add_argument("--snapshot-sha256", required=True)
    parser.add_argument("--local-wheel", type=Path, required=True)
    args = parser.parse_args()
    try:
        answer = preflight(args.snapshot, args.pins, args.snapshot_sha256, args.local_wheel)
    except (OSError, ValueError, TypeError, RecursionError, ET.ParseError,
            zipfile.BadZipFile, subprocess.TimeoutExpired):
        parser.exit(2, "cannot assess the pinned local CellML native parser\n")
    sys.stdout.buffer.write(audit.json_bytes(answer))


if __name__ == "__main__":
    main()
