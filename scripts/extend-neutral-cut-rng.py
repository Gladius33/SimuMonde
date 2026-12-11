#!/usr/bin/env python3
"""Bind a frozen neutral pair and a standalone RNG scenario to the same save."""
import argparse
import hmac
import json
import os
from pathlib import Path
import runpy
import struct
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
RECEIVER = runpy.run_path(str(HERE / "receive-neutral-world-cut.py"))
TOOLS = RECEIVER["TOOLS"]
sha, wire, require = (TOOLS[k] for k in ("sha", "wire", "require"))
SOURCE = runpy.run_path(str(HERE / "legacy-source-reader.py"))
SEED = runpy.run_path(str(HERE / "seed-scenario-from-legacy-rng.py"))
NATIVE = runpy.run_path(str(HERE / "pinned-native-publication.py"))
SCHEMA = "simumonde-neutral-cut-rng-overlay-v1"
REVIEW = "simumonde-neutral-cut-rng-overlay-plan-v1"
MAGIC = b"SMCUTR01"
LENGTHS = struct.Struct("<III")
MAX = TOOLS["MAX_BUNDLE"] + TOOLS["MAX_PART"] + TOOLS["MAX_HEADER"] + 20
PLAN = b"draw 0 4294967295\n"
STEP_MS = 100


def read(path, limit):
    return SOURCE["regular_input"](path, "neutral cut RNG input", limit=limit)[0]


def exact_pin(raw, pin):
    require(SOURCE["digest"](pin) and hmac.compare_digest(sha(raw), pin))


def reviewed_inputs(args, work):
    base = read(args.cut, TOOLS["MAX_BUNDLE"])
    exact_pin(base, args.cut_sha256)
    require(SOURCE["digest"](args.scenario_sha256)
            and SOURCE["digest"](args.cut_review_sha256)
            and SOURCE["digest"](args.source_sha256))
    prior_review, _ = RECEIVER["decode"](base, args.cut_sha256, args.cut_review_sha256)
    require(prior_review["source_sha256"] == args.source_sha256)
    step_plan = work / "one-draw.plan"
    step_plan.write_bytes(PLAN)
    seed, _ = SEED["prepared"](args.source, base_pin=args.source_sha256,
                               journal=None, pins=None, plan=step_plan, plan_pin=sha(PLAN), tick=STEP_MS)
    projection = seed["projection"]
    require(projection["source"] == prior_review["navigation"]["source"]
            == prior_review["admission"]["source"]
            and projection["legacy_version"] == 3)
    report = {"schema": REVIEW, "cut_sha256": args.cut_sha256,
              "cut_review_sha256": args.cut_review_sha256, "source_sha256": args.source_sha256,
              "scenario_sha256": args.scenario_sha256, "plan_sha256": sha(PLAN), "step_input_ms": STEP_MS,
              "seed_plan": seed, "scope": "independent-rng-continuation-only", "world_state_migrated": False,
              "shared_live_state": False}
    return report, base, seed
