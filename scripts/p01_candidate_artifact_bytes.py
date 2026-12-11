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


def verify_entry(path, entry, revision, *, native_header=False):
    """Match the actual kit, inner archive, and binary without executing them."""
    target = entry["target"]
    require(target in TARGETS, "unsupported matrix target")
    inventory = inspect(path, entry["kit_sha256"], revision, target, native_header=native_header)
    actual_runtime = inventory["kit_members"]["runtime.tar"]["sha256"]
    program = inventory["runtime_members"][inventory["runtime_program"]]
    require(hmac.compare_digest(actual_runtime, entry["runtime_sha256"]),
            "actual runtime archive disagrees with candidate evidence")
    require(hmac.compare_digest(program["sha256"], entry["binary_sha256"]),
            "actual executable disagrees with candidate evidence")
    result = {"target": target, "kit_sha256": inventory["kit_sha256"], "runtime_sha256": actual_runtime,
              "binary_sha256": program["sha256"], "binary_size": program["size_bytes"],
              "installer_sha256": inventory["kit_members"]["install-p01-runtime.py"]["sha256"]}
    if native_header:
        result["native_header"] = inventory["native_header"]
    return result


def verify_candidate(matrix_path, pin, revision, kit_specs, *, allow_partial=False,
                     expected_installer=None, native_headers=False):
    """Require one exact kit per target by default; never print partial success."""
    require(expected_installer is None or MATRIX["digest"](expected_installer),
            "expected a lowercase installer SHA-256")
    matrix = check_matrix(matrix_path, pin, revision)
    candidates = {}
    for spec in kit_specs:
        target, separator, path = spec.partition("=")
        require(separator and path and target in TARGETS, "expected TARGET=KIT for a declared target")
        require(target not in candidates, "duplicate kit target")
        candidates[target] = Path(path)
    require(candidates and (allow_partial or set(candidates) == set(TARGETS)),
            "all three exact target kits are required unless --allow-partial is specified")
    by_target = {entry["target"]: entry for entry in matrix["targets"]}
    rows = [verify_entry(candidates[target], by_target[target], revision, native_header=native_headers)
            for target in TARGETS if target in candidates]
    installers = {row["installer_sha256"] for row in rows}
    require(len(installers) == 1, "same-revision kits have different installers")
    installer = next(iter(installers))
    require(expected_installer is None or hmac.compare_digest(installer, expected_installer),
            "actual installer disagrees with independently pinned installer")
    missing = [target for target in TARGETS if target not in candidates]
    return {"schema": SCHEMA, "revision": revision, "candidate_evidence_sha256": pin,
            "verified_targets": rows, "missing_targets": missing, "all_artifact_bytes_verified": not missing,
            "same_installer_in_all_three_kits": not missing,
            "installer_independently_pinned": expected_installer is not None,
            "did_execute_packaged_content": False, "publication_status": MATRIX["PUBLICATION"],
            "clinical_validation": False}
