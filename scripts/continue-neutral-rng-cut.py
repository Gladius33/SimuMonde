#!/usr/bin/env python3
"""Commit navigation, admission and a standalone draw from one frozen cut."""
import argparse
import json
import os
from pathlib import Path
import runpy
import struct
import subprocess
import sys
import tempfile
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
RNG = runpy.run_path(str(HERE / "extend-neutral-cut-rng.py"))
TWO = runpy.run_path(str(HERE / "continue-neutral-world-cut.py"))
sha, wire, require, read, exact_pin = (RNG[k] for k in ("sha", "wire", "require", "read", "exact_pin"))
MAGIC = b"SMCUTR02"
LENGTHS = struct.Struct("<III")
MAX = RNG["MAX"]
MAX_GENERATION = 32


def encode(plan, two, rng, state):
    header = wire({"schema": "simumonde-neutral-rng-cut-successor-v1",
                   "operation": plan, "operation_sha256": sha(wire(plan)), "rng_state": state,
                   "members": {"neutral_successor_sha256": sha(two), "rng_checkpoint_sha256": sha(rng)}})
    require(0 < len(header) <= RNG["TOOLS"]["MAX_HEADER"] and 0 < len(two) <= TWO["MAX"]
            and 0 < len(rng) <= RNG["TOOLS"]["MAX_PART"])
    return MAGIC + LENGTHS.pack(len(header), len(two), len(rng)) + header + two + rng


def frontier(args):
    origin_raw = read(args.overlay, MAX)
    review, starting_pair, initial_rng = RNG["decode"](origin_raw, args.overlay_sha256, args.review_sha256)
    operators = {k: getattr(args, k + "_sha256") for k in TWO["KINDS"]}
    arguments = SimpleNamespace(original_review_sha256=review["cut_review_sha256"],
                                parent_sha256=sha(starting_pair))
    root_plan, root_bodies = TWO["initial"](arguments, starting_pair, operators)
    if args.parent is None:
        require(args.parent_sha256 is None)
        return review, root_plan, root_bodies, None, initial_rng, initial_rng, args.overlay_sha256
    raw = read(args.parent, MAX)
    exact_pin(raw, args.parent_sha256)
    offset = len(MAGIC) + LENGTHS.size
    require(raw.startswith(MAGIC) and offset <= len(raw))
    h, n, r = LENGTHS.unpack_from(raw, len(MAGIC))
    require(0 < h <= RNG["TOOLS"]["MAX_HEADER"] and 0 < n <= TWO["MAX"]
            and 0 < r <= RNG["TOOLS"]["MAX_PART"] and offset + h + n + r == len(raw))
    record = json.loads(raw[offset:offset+h].decode("ascii"))
    pair, checkpoint = raw[offset+h:offset+h+n], raw[offset+h+n:]
    prev = record["operation"]
    generation = prev["generation"]
    require(type(generation) is int and 1 <= generation < MAX_GENERATION
            and RNG["SOURCE"]["digest"](prev["parent_sha256"]))
    pair_plan, bodies, evidence = TWO["decode_successor"](pair, review["cut_review_sha256"], operators)
    require(pair_plan["generation"] == generation
            and prev == operation(args, prev["parent_sha256"], pair_plan, prev["rng_input_sha256"], review)
            and RNG["SOURCE"]["digest"](prev["rng_input_sha256"])
            and type(record["rng_state"]) is int and 0 < record["rng_state"] <= 0xffffffff
            and encode(prev, pair, checkpoint, record["rng_state"]) == raw)
    if generation == 1:
        require(pair_plan == root_plan and prev["parent_sha256"] == args.overlay_sha256
                and prev["rng_input_sha256"] == sha(initial_rng))
    next_pair = TWO["next_plan"](sha(pair), review["cut_review_sha256"], generation, bodies, operators)
    return review, next_pair, bodies, evidence, checkpoint, initial_rng, args.parent_sha256


def operation(args, parent, pair_plan, rng_input_sha256, review):
    return {"schema": "simumonde-neutral-rng-cut-step-plan-v1", "generation": pair_plan["generation"],
            "root_overlay_sha256": args.overlay_sha256, "overlay_review_sha256": args.review_sha256,
            "parent_sha256": parent, "pair_plan_sha256": sha(wire(pair_plan)),
            "rng_input_sha256": rng_input_sha256, "scenario_sha256": review["scenario_sha256"],
            "rng_step_ms": RNG["STEP_MS"], "shared_live_state": False, "world_state_migrated": False}
