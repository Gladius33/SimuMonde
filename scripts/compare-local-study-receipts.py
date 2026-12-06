#!/usr/bin/env python3
"""Compare two local execution records; neither provenance authenticity nor state restoration is attested."""
import argparse
import hashlib
import importlib.util
import json
from pathlib import Path
import re
import stat

MAX_RECEIPT = 4 * 1024 * 1024
DIGEST = re.compile(r"[a-f0-9]{64}")
REVISION = re.compile(r"[a-f0-9]{40}")
IDENTITY_FIELDS = {
    "pulse-4.4.0": {"entrypoint_sha256", "technical_asset_manifest_sha256"},
    "biogears-8.2.0": {"entrypoint_sha256"},
    "physicell-1.14.2": {"entrypoint_sha256", "fixture_settings_sha256"},
}
HASH_FIELDS = ("kit_sha256", "runtime_sha256", "program_sha256", "request_sha256", "output_sha256")
FLAGS = ("includes_vendor_assets", "state_coupling", "clinical_validation", "delivery_authorized")
FIELDS = {"schema", "revision", "selected_engine", "native_executed", "provider_identity", "rendered_output",
          *HASH_FIELDS, *FLAGS}


def require(ok, message):
    if not ok:
        raise ValueError(message)


def sha(body):
    return hashlib.sha256(body).hexdigest()


def canonical(body):
    return (json.dumps(body, separators=(",", ":"), sort_keys=True, ensure_ascii=True) + "\n").encode("ascii")


def biogears_libraries_sha256():
    source=Path(__file__).parent.parent/"tools/pulse-evaluation/biogears_assets.py"
    spec=importlib.util.spec_from_file_location("_repeat_verified_biogears_assets",source)
    assets=importlib.util.module_from_spec(spec)
    spec.loader.exec_module(assets)
    return assets.fingerprint()


def checked(raw):
    require(type(raw) is bytes and 0 < len(raw) <= MAX_RECEIPT and raw.isascii(), "invalid local receipt bytes")
    result = json.loads(raw)
    require(type(result) is dict and set(result) == FIELDS and canonical(result) == raw,
            "noncanonical or incomplete local receipt")
    require(result["schema"] == "simumonde-local-study-kit-receipt-v2" and result["native_executed"] is True
            and all(result[key] is False for key in FLAGS), "not an eligible native execution receipt")
    require(type(result["revision"]) is str and REVISION.fullmatch(result["revision"])
            and all(type(result[key]) is str and DIGEST.fullmatch(result[key]) for key in HASH_FIELDS),
            "invalid known identity")
    engine = result["selected_engine"]
    provenance = result["provider_identity"]
    require(type(engine) is str and type(provenance) is dict, "missing explicit engine identity")
    if engine == "osp-simmodel-native":
        require(provenance == {"scope": "bridge-pinned-inputs-not-transitive-runtime",
                               "runtime_binding": "osp-pinned-three-objects-and-two-immutable-cases-v1"},
                "unknown transport binding")
    elif engine == "biogears-8.2.0" and "biogears_libraries_sha256" in provenance:
        require(set(provenance)=={"scope","entrypoint_sha256","biogears_libraries_sha256"}
                and provenance["scope"]=="entrypoint-and-pinned-sdk-objects-not-host-runtime"
                and type(provenance["entrypoint_sha256"]) is str and DIGEST.fullmatch(provenance["entrypoint_sha256"])
                and provenance["biogears_libraries_sha256"]==biogears_libraries_sha256(),
                "unknown pinned BioGears SDK binding")
    else:
        identity_fields = IDENTITY_FIELDS.get(engine)
        require(identity_fields is not None and set(provenance) == {"scope", *identity_fields}
                and provenance["scope"] == "entrypoint-and-explicit-assets-not-transitive-runtime"
                and all(type(provenance[key]) is str and DIGEST.fullmatch(provenance[key]) for key in identity_fields),
                "unknown native input binding")
    output = result["rendered_output"]
    require(type(output) is str and output.isascii() and output.endswith("\n") and 0 < len(output) <= 524288
            and sha(output.encode("ascii")) == result["output_sha256"], "recorded outputs do not match")
    header, _, payload = output.partition("\n")
    policy, engine_header, scope, outcome, coupling = (header.split("\t") + [""] * 5)[:5]
    require(header.count("\t") == 4 and policy == "simumonde-fictional-study-route-v1" and engine_header == engine
            and bool(scope) and outcome == "native-result" and coupling == "no-fallback-no-coupling" and bool(payload),
            "recorded output is not the selected native result")
    return result


def compare(left, right):
    a, b = checked(left), checked(right)
    for field in ("revision", "kit_sha256", "runtime_sha256", "program_sha256", "request_sha256",
                  "selected_engine", "provider_identity"):
        require(a[field] == b[field], "incomparable native execution receipts: " + field)
    return {"schema": "simumonde-local-study-repeat-comparison-v1", "revision": a["revision"],
            "selected_engine": a["selected_engine"], "request_sha256": a["request_sha256"],
            "receipts": [sha(left), sha(right)], "output_sha256": [a["output_sha256"], b["output_sha256"]],
            "exact_output_match": a["rendered_output"] == b["rendered_output"],
            "same_record_bytes": left == right, "independent_execution_established": False,
            "authenticity_established": False, "native_state_restoration_tested": False, "clinical_validation": False}


def read(path):
    info = path.lstat()
    require(stat.S_ISREG(info.st_mode) and 0 < info.st_size <= MAX_RECEIPT, "expected bounded receipt file")
    with path.open("rb") as stream:
        return stream.read(MAX_RECEIPT + 1)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("left", type=Path)
    parser.add_argument("right", type=Path)
    options = parser.parse_args()
    try:
        result = compare(read(options.left), read(options.right))
    except (OSError, ValueError, RecursionError) as error:
        parser.exit(2, f"local study comparison refused: {error}\n")
    print(canonical(result).decode("ascii").strip())
    return 0 if result["exact_output_match"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
