#!/usr/bin/env python3
"""Review independent Rust continuations of one exact historical v3 cut."""
import argparse
import hashlib
import hmac
import json
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
SCHEMA = "simumonde-neutral-world-cut-review-v1"
LAYOUT = "v0.4.126-base"
NAVIGATION = "legacy-base-navigation-cut"
MAP_LAYOUT = "v0.4.126-base-full"
PLACES = ("market", "clinic", "farm", "homes", "depot")


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def wire(record):
    return (json.dumps(record, sort_keys=True, separators=(",", ":"), ensure_ascii=True,
                       allow_nan=False) + "\n").encode("ascii")


def require(ok):
    if not ok:
        raise ValueError("the two neutral continuations did not verify")


def prepare(args, work):
    reader = runpy.run_path(str(HERE / "legacy-source-reader.py"))
    require(all(reader["digest"](pin) for pin in
                (args.source_sha256, args.navigation_sha256, args.admission_sha256)))
    require(0 <= args.ttl_seconds <= 86400)
    source, retained_records = reader["captured_native_source"](
        args.source, None, None, None, base_pin=args.source_sha256,
    )
    require(retained_records is None and hmac.compare_digest(sha(source), args.source_sha256))
    snapshot = work / "frozen.json"
    # Both component adapters read copies of precisely these bytes, not two
    # captures of a mutable filesystem path or a detached journal.
    snapshot.write_bytes(source)
    artifacts = {}
    evidence = {}
    nav = runpy.run_path(str(HERE / "migrate-pinned-legacy-navigation.py"))
    artifacts["navigation"] = nav["project"](snapshot, args.source_sha256, None, None, None, None,
                                               layout=LAYOUT, evidence_out=evidence)
    mapev = {}
    adm = runpy.run_path(str(HERE / "export-legacy-neutral-admission.py"))
    artifacts["admission"] = adm["export_map"](snapshot, args.source_sha256, layout=MAP_LAYOUT,
                                               places=PLACES, evidence_out=mapev)
    artifacts["registry"] = adm["full_registry_manifest"]()
    require(evidence == mapev and evidence.get("evidence") == "verified_bare")
    native = runpy.run_path(str(HERE / "pinned-native-publication.py"))
    nav_plan = native["preflight_navigation"](
        artifacts["navigation"], args.navigation_bin, args.navigation_sha256,
        profile=NAVIGATION, source_evidence=evidence,
    )
    adm_plan = native["preflight_clock_admission"](
        artifacts["admission"], args.admission_bin, args.admission_sha256, args.ttl_seconds,
        places=5, source_evidence=mapev, clock_registry=artifacts["registry"],
    )
    n, a = json.loads(nav_plan), json.loads(adm_plan)
    require(n["source"] == a["source"] == evidence and n["population"] == a["residents"])
    require(n["native_sha256"] == args.navigation_sha256 and a["native_sha256"] == args.admission_sha256)
    require(hmac.compare_digest(sha(snapshot.read_bytes()), args.source_sha256))
    artifacts["navigation_review"] = sha(nav_plan)
    artifacts["admission_review"] = sha(adm_plan)
    report = {"schema": SCHEMA, "source_sha256": args.source_sha256,
              "population": n["population"], "navigation": n, "admission": a,
              "navigation_review_sha256": artifacts["navigation_review"],
              "admission_review_sha256": artifacts["admission_review"],
              "published": False, "shared_live_state": False, "world_state_migrated": False}
    return report, artifacts


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("--source-sha256", required=True)
    for name in ("navigation", "admission"):
        parser.add_argument(f"--{name}-bin", type=Path, required=True)
        parser.add_argument(f"--{name}-sha256", required=True)
    parser.add_argument("--ttl-seconds", type=int, required=True)
    args = parser.parse_args()
    try:
        with tempfile.TemporaryDirectory(prefix="simumonde-reviewed-cut-") as directory:
            report, _ = prepare(args, Path(directory))
    except (OSError, ValueError, KeyError, TypeError, RecursionError, OverflowError, subprocess.SubprocessError):
        parser.exit(2, "joint neutral cut refused\n")
    sys.stdout.buffer.write(wire(report))


if __name__ == "__main__":
    main()
