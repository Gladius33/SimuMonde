#!/usr/bin/env python3
"""Stage a fresh Linux scenario with only the RNG state from a pinned save."""
import argparse
import hashlib
import hmac
import json
import os
from pathlib import Path
import runpy
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def prepared(source, *, base_pin, journal, pins, plan, plan_pin, tick,
             compaction=None, predecessor=None):
    if type(tick) is not int or not 1 <= tick <= 1000:
        raise ValueError("invalid native tick duration")
    reader = runpy.run_path(str(HERE / "legacy-source-reader.py"))
    if not reader["digest"](plan_pin):
        raise ValueError("invalid plan pin")
    plan_bytes, _ = reader["regular_input"](plan, "reviewed step plan", limit=16 * 1024)
    if not hmac.compare_digest(sha(plan_bytes), plan_pin):
        raise ValueError("reviewed plan SHA-256 disagrees")
    rng = runpy.run_path(str(HERE / "export-legacy-rng-state.py"))
    report = rng["verified_projection"](source, base_pin=base_pin, journal=journal, pins=pins,
                                        compaction=compaction, predecessor=predecessor)
    return {
        "schema": "simumonde-scenario-rng-seed-plan-v1",
        "scope": "fresh-neutral-scenario-rng-only",
        "tick_ms": tick,
        "plan_sha256": plan_pin,
        "projection": report,
    }, plan_bytes


def wire(report):
    return (json.dumps(report, sort_keys=True, separators=(",", ":"), ensure_ascii=True) + "\n").encode("ascii")


def publish(report, plan_bytes, native, native_pin, destination, reviewed):
    destination = destination.absolute()
    if not hmac.compare_digest(sha(wire(report)), reviewed) or os.path.lexists(destination):
        raise ValueError("reviewed seed plan differs or destination already exists")
    publisher = runpy.run_path(str(HERE / "pinned-native-publication.py"))
    with publisher["verified_linux_runner"](native, native_pin) as run, tempfile.TemporaryDirectory(
            prefix=".simumonde-rng-stage-", dir=destination.parent) as temp:
        stage = Path(temp)
        plan = stage / "reviewed.plan"
        checkpoint = stage / "candidate"
        plan.write_bytes(plan_bytes)
        seed = report["projection"]["state"]
        tick = report["tick_ms"]
        init = run("init-rng-state", checkpoint, str(tick), str(seed), plan)
        status = run("status", checkpoint)
        if any(result.returncode or result.stderr or len(result.stdout) > 2048 for result in (init, status)):
            raise ValueError("native seed was refused")
        observed = json.loads(status.stdout)
        if init.stdout != status.stdout or observed.get("tick") != 0 or observed.get("rng_state") != seed or observed.get("tick_ms") != tick:
            raise ValueError("native seed readback disagrees")
        # No overwrite, including a concurrent publication. Source and plan
        # are never written. This is not a power-loss durability guarantee.
        os.link(checkpoint, destination)
    return report | {"published": True}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    p = parser.add_mutually_exclusive_group(required=True)
    p.add_argument("--base-sha256")
    p.add_argument("--capture-pins", type=Path)
    parser.add_argument("--journal", type=Path)
    parser.add_argument("--legacy-compaction-intent", type=Path)
    parser.add_argument("--legacy-compaction-predecessor", type=Path)
    parser.add_argument("--plan", type=Path, required=True)
    parser.add_argument("--plan-sha256", required=True)
    parser.add_argument("--tick-ms", type=int, required=True)
    parser.add_argument("--destination", type=Path)
    parser.add_argument("--reviewed-seed-plan-sha256")
    parser.add_argument("--native", type=Path)
    parser.add_argument("--native-sha256")
    args = parser.parse_args()
    optional = [args.destination, args.reviewed_seed_plan_sha256, args.native, args.native_sha256]
    if any(v is not None for v in optional) and not all(v is not None for v in optional):
        parser.error("publication requires destination, review, native receiver, and receiver pin")
    try:
        report, plan = prepared(args.source, base_pin=args.base_sha256, journal=args.journal,
                                pins=args.capture_pins, plan=args.plan, plan_pin=args.plan_sha256,
                                tick=args.tick_ms, compaction=args.legacy_compaction_intent,
                                predecessor=args.legacy_compaction_predecessor)
        if args.destination is not None:
            report = publish(report, plan, args.native, args.native_sha256, args.destination,
                             args.reviewed_seed_plan_sha256)
    except (OSError, ValueError, KeyError, TypeError, RecursionError, subprocess.SubprocessError):
        parser.exit(2, "pinned legacy RNG scenario refused\n")
    import sys
    sys.stdout.buffer.write(wire(report))


if __name__ == "__main__":
    main()
