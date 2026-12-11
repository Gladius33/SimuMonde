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


def prepared(source, *, base_pin, journal, pins, plan, plan_pin, tick):
    if type(tick) is not int or not 1 <= tick <= 1000:
        raise ValueError("invalid native tick duration")
    reader = runpy.run_path(str(HERE / "legacy-source-reader.py"))
    if not reader["digest"](plan_pin):
        raise ValueError("invalid plan pin")
    plan_bytes, _ = reader["regular_input"](plan, "reviewed step plan", limit=16 * 1024)
    if not hmac.compare_digest(sha(plan_bytes), plan_pin):
        raise ValueError("reviewed plan SHA-256 disagrees")
    rng = runpy.run_path(str(HERE / "export-legacy-rng-state.py"))
    report = rng["verified_projection"](source, base_pin=base_pin, journal=journal, pins=pins)
    return {
        "schema": "simumonde-scenario-rng-seed-plan-v1",
        "scope": "fresh-neutral-scenario-rng-only",
        "tick_ms": tick,
        "plan_sha256": plan_pin,
        "projection": report,
    }, plan_bytes


def wire(report):
    return (json.dumps(report, sort_keys=True, separators=(",", ":"), ensure_ascii=True) + "\n").encode("ascii")
