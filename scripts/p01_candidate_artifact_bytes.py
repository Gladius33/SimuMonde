"""Audit actual P01 artifact bytes against an independently pinned matrix."""
import hashlib
import hmac
from pathlib import Path
import runpy

from p01_recipient_inventory import inspect

MATRIX = runpy.run_path(str(Path(__file__).with_name("assemble-p01-candidate-evidence.py")))
require = MATRIX["require"]
TARGETS = MATRIX["TARGETS"]
SCHEMA = "simumonde-p01-candidate-artifact-bytes-v1"


def check_matrix(path, pin, revision):
    """Refuse an unpinned or noncanonical candidate matrix before opening a kit."""
    path = Path(path)
    require(MATRIX["digest"](pin), "expected a lowercase matrix SHA-256")
    # Read once. Match the exact bytes that are interpreted below.
    raw = MATRIX["read_record_bytes"](path)
    require(hmac.compare_digest(hashlib.sha256(raw).hexdigest(), pin), "candidate matrix SHA-256 mismatch")
    return MATRIX["validate_matrix"](raw, revision)


def verify_entry(path, entry, revision):
    """Match the actual kit, inner archive, and binary without executing them."""
    target = entry["target"]
    require(target in TARGETS, "unsupported matrix target")
    inventory = inspect(path, entry["kit_sha256"], revision, target)
    actual_runtime = inventory["kit_members"]["runtime.tar"]["sha256"]
    program = inventory["runtime_members"][inventory["runtime_program"]]
    require(hmac.compare_digest(actual_runtime, entry["runtime_sha256"]),
            "actual runtime archive disagrees with candidate evidence")
    require(hmac.compare_digest(program["sha256"], entry["binary_sha256"]),
            "actual executable disagrees with candidate evidence")
    return {"target": target, "kit_sha256": inventory["kit_sha256"], "runtime_sha256": actual_runtime,
            "binary_sha256": program["sha256"], "binary_size": program["size_bytes"],
            "installer_sha256": inventory["kit_members"]["install-p01-runtime.py"]["sha256"]}
