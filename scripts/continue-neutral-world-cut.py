#!/usr/bin/env python3
"""Stage two independent neutral checkpoint steps and commit them together."""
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
RECEIVE = runpy.run_path(str(HERE / "receive-neutral-world-cut.py"))
TOOLS = RECEIVE["TOOLS"]
sha, wire, require = (TOOLS[k] for k in ("sha", "wire", "require"))
KINDS = TOOLS["MEMBERS"]
NATIVE = runpy.run_path(str(HERE / "pinned-native-publication.py"))
READER = runpy.run_path(str(HERE / "legacy-source-reader.py"))
MAGIC = b"SMCUTNX1"
PATTERN = struct.Struct("<III")
MAX = TOOLS["MAX_BUNDLE"]
PLAN = "simumonde-neutral-world-cut-step-plan-v1"
SCHEMA = "simumonde-neutral-world-cut-successor-v1"
ELAPSED = {"navigation": 100, "admission": 1000}


def read_bounded(path, limit=MAX):
    return READER["regular_input"](path, "neutral cut step", limit=limit)[0]


def member_receipts(bodies):
    return {k: {"size_bytes": len(bodies[k]), "sha256": sha(bodies[k])} for k in KINDS}


def next_plan(parent, origin, generation, bodies, operators):
    """Describe the exact intended input, without loading a native runner."""
    require(type(generation) is int and 0 <= generation < 65535)
    return {
        "schema": PLAN,
        "parent_sha256": parent,
        "original_review_sha256": origin,
        "generation": generation + 1,
        "members": member_receipts(bodies),
        "operators": operators,
        "elapsed_input_ms_per_operator": ELAPSED,
        "shared_live_state": False,
        "world_state_migrated": False,
    }


def initial(args, raw, operators):
    review, bodies = RECEIVE["decode"](raw, args.parent_sha256, args.original_review_sha256)
    require(all(operators[k] == review[k]["native_sha256"] for k in KINDS))
    return next_plan(args.parent_sha256, args.original_review_sha256, 0, bodies, operators), bodies
