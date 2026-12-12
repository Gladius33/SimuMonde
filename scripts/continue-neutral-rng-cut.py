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


def root_state(args):
    origin_raw = read(args.overlay, MAX)
    review, starting_pair, initial_rng = RNG["decode"](origin_raw, args.overlay_sha256, args.review_sha256)
    operators = {k: getattr(args, k + "_sha256") for k in TWO["KINDS"]}
    arguments = SimpleNamespace(original_review_sha256=review["cut_review_sha256"],
                                parent_sha256=sha(starting_pair),
                                same_elapsed=getattr(args, "same_elapsed", False),
                                resume_paused_navigation=getattr(args, "paused_genesis", False))
    root_plan, root_bodies = TWO["initial"](arguments, starting_pair, operators)
    return review, root_plan, root_bodies, initial_rng


def last_cut(args, review, root_plan, initial_rng):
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
    require(type(generation) is int and 1 <= generation <= MAX_GENERATION
            and RNG["SOURCE"]["digest"](prev["parent_sha256"]))
    pair_plan, bodies, evidence = TWO["decode_successor"](pair, review["cut_review_sha256"], root_plan["operators"])
    require(pair_plan["generation"] == generation
            and pair_plan["elapsed_input_ms_per_operator"] == root_plan["elapsed_input_ms_per_operator"]
            and pair_plan.get("regional_layout") == root_plan.get("regional_layout")
            and prev == operation(args, prev["parent_sha256"], pair_plan, prev["rng_input_sha256"], review)
            and RNG["SOURCE"]["digest"](prev["rng_input_sha256"])
            and type(record["rng_state"]) is int and 0 < record["rng_state"] <= 0xffffffff
            and encode(prev, pair, checkpoint, record["rng_state"]) == raw)
    if generation == 1:
        require(pair_plan == root_plan and prev["parent_sha256"] == args.overlay_sha256
                and prev["rng_input_sha256"] == sha(initial_rng))
    return prev, pair, pair_plan, bodies, evidence, checkpoint, record["rng_state"], raw


def frontier(args):
    review, root_plan, root_bodies, initial_rng = root_state(args)
    if args.parent is None:
        require(args.parent_sha256 is None)
        return review, root_plan, root_bodies, None, initial_rng, initial_rng, args.overlay_sha256, review["seed_plan"]["projection"]["state"]
    prev, pair, pair_plan, bodies, evidence, checkpoint, state, _ = last_cut(args, review, root_plan, initial_rng)
    generation = prev["generation"]
    require(generation < MAX_GENERATION)
    next_pair = TWO["next_plan"](sha(pair), review["cut_review_sha256"], generation, bodies,
                                 pair_plan["operators"], getattr(args, "same_elapsed", False),
                                 pair_plan.get("regional_layout", TWO["TOOLS"]["LAYOUT"]))
    return review, next_pair, bodies, evidence, checkpoint, initial_rng, args.parent_sha256, state

def operation(args, parent, pair_plan, rng_input_sha256, review):
    clock = ({"equal_elapsed_input_ms": RNG["STEP_MS"]}
             if pair_plan["elapsed_input_ms_per_operator"] == TWO["SHARED_ELAPSED"] else {})
    regional = {"regional_layout": pair_plan["regional_layout"]} if "regional_layout" in pair_plan else {}
    paused = getattr(args, "paused_genesis", False)
    genesis = {"paused_navigation_genesis": True} if paused else {}
    require(pair_plan.get("resume_paused_navigation", False)
            is (paused and pair_plan["generation"] == 1))
    return {"schema": "simumonde-neutral-rng-cut-step-plan-v1", "generation": pair_plan["generation"],
            "root_overlay_sha256": args.overlay_sha256, "overlay_review_sha256": args.review_sha256,
            "parent_sha256": parent, "pair_plan_sha256": sha(wire(pair_plan)),
            "rng_input_sha256": rng_input_sha256, "scenario_sha256": review["scenario_sha256"],
            "rng_step_ms": RNG["STEP_MS"], "shared_live_state": False, "world_state_migrated": False,
            **clock, **regional, **genesis}


def step_rng(run, path, tick):
    applied = json.loads(TWO["checked"](run(
        "advance-guarded", path, f"neutral-rng-joint-step-{tick:02}", str(RNG["STEP_MS"]))))
    observed = json.loads(TWO["checked"](run("status", path)))
    require(applied["outcome"] == "applied" and applied["result"]["state"] == observed
            and observed["tick"] == tick and observed["tick_ms"] == RNG["STEP_MS"]
            and observed["plan_length"] == 1 and observed["debt_ms"] == observed["dropped_ms"] == 0
            and type(observed["rng_state"]) is int and 0 < observed["rng_state"] <= 0xffffffff)
    return observed["rng_state"]


def stage_draw(args, work, review, plan, initial_rng, parent_rng, parent_state):
    origin, parent = work / "rng.initial", work / "rng.parent"
    origin.write_bytes(initial_rng)
    parent.write_bytes(parent_rng)
    start = review["seed_plan"]["projection"]["state"]
    with RNG["NATIVE"]["verified_linux_runner"](args.scenario_bin, review["scenario_sha256"]) as run:
        RNG["verify_rng"](run, origin, review, initial_rng)
        for tick in range(1, plan["generation"]):
            start = step_rng(run, origin, tick)
        require(start == parent_state and read(origin, RNG["TOOLS"]["MAX_PART"]) == parent_rng)
        state = step_rng(run, parent, plan["generation"])
        return read(parent, RNG["TOOLS"]["MAX_PART"]), state


def advance_pair(args, review, pair_plan, bodies, prior):
    visible, evidence = TWO["stage"](args, pair_plan, bodies)
    if prior is not None:
        for name, counter in (("navigation", "tick"), ("admission", "tick"), ("admission", "revision")):
            require(prior[name]["to_" + counter] == evidence[name]["from_" + counter])
        require(prior["navigation"]["population"] == evidence["navigation"]["population"])
        if pair_plan["elapsed_input_ms_per_operator"] == TWO["SHARED_ELAPSED"]:
            require(prior["admission"]["to_debt_ms"] == evidence["admission"]["from_debt_ms"])
    pair = TWO["encode"](pair_plan, visible, evidence)
    require(TWO["decode_successor"](pair, review["cut_review_sha256"], pair_plan["operators"])
            == (pair_plan, visible, evidence))
    return pair, visible, evidence


def reconstruct(args, review, root_plan, root_bodies, initial, count):
    """Derive exact bytes from the root, never by promoting a recorded receipt."""
    require(type(count) is int and 1 <= count <= MAX_GENERATION)
    bodies, pair_plan, prior = root_bodies, root_plan, None
    parent = args.overlay_sha256
    rng_pin = sha(initial)
    with tempfile.TemporaryDirectory(prefix="simumonde-only-replay-") as folder, \
         RNG["NATIVE"]["verified_linux_runner"](args.scenario_bin, review["scenario_sha256"]) as run:
        scenario = Path(folder) / "scenario"
        scenario.write_bytes(initial)
        RNG["verify_rng"](run, scenario, review, initial)
        for generation in range(1, count + 1):
            plan = operation(args, parent, pair_plan, rng_pin, review)
            require(plan["generation"] == generation)
            state = step_rng(run, scenario, generation)
            rng = read(scenario, RNG["TOOLS"]["MAX_PART"])
            pair, bodies, prior = advance_pair(args, review, pair_plan, bodies, prior)
            last = encode(plan, pair, rng, state)
            require(len(last) <= MAX)
            parent, rng_pin = sha(last), sha(rng)
            pair_plan = TWO["next_plan"](sha(pair), review["cut_review_sha256"], generation, bodies,
                                         root_plan["operators"], getattr(args, "same_elapsed", False),
                                         root_plan.get("regional_layout", TWO["TOOLS"]["LAYOUT"]))
    return last


def apply(args, work, plan, review, pair_plan, bodies, prior, initial_rng, parent_rng, parent_state):
    rng, state = stage_draw(args, work, review, plan, initial_rng, parent_rng, parent_state)
    pair, _, evidence = advance_pair(args, review, pair_plan, bodies, prior)
    successor = encode(plan, pair, rng, state)
    require(len(successor) <= MAX)
    RNG["emit"](args.destination, successor)
    return {"schema": "simumonde-neutral-rng-cut-successor-v1", "generation": plan["generation"],
            "successor_sha256": sha(successor), "plan_sha256": args.expect_plan_sha256,
            "navigation": evidence["navigation"], "admission": evidence["admission"],
            "rng": {"tick": plan["generation"], "state": state, "checkpoint_sha256": sha(rng)},
            "published": True, "shared_live_state": False, "world_state_migrated": False}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("overlay", type=Path)
    parser.add_argument("--same-elapsed", action="store_true")
    parser.add_argument("--paused-genesis", action="store_true",
                        help="Require a paused original; resume navigation once at generation one")
    parser.add_argument("--parent", type=Path)
    for name in ("overlay-sha256", "review-sha256", "navigation-sha256", "admission-sha256"):
        parser.add_argument("--" + name, required=True)
    parser.add_argument("--parent-sha256")
    parser.add_argument("--expect-plan-sha256")
    parser.add_argument("--destination", type=Path)
    for name in ("navigation", "admission", "scenario"):
        parser.add_argument(f"--{name}-bin", type=Path)
    args = parser.parse_args()
    try:
        bins = [args.navigation_bin, args.admission_bin, args.scenario_bin]
        if args.destination is None:
            require(args.expect_plan_sha256 is None and not any(bins))
        else:
            require(all(bins) and not os.path.lexists(args.destination))
        review, pair, bodies, prior, rng, initial, parent, state = frontier(args)
        plan = operation(args, parent, pair, sha(rng), review)
        result = plan
        if args.destination is not None:
            exact_pin(wire(plan), args.expect_plan_sha256)
            if args.parent is not None:
                # A canonical, pinned observation is not proof of its history.
                # Independently re-derive all owners before advancing any one.
                root_review, root_plan, root_bodies, root_rng = root_state(args)
                captured = read(args.parent, MAX)
                exact_pin(captured, args.parent_sha256)
                require(reconstruct(args, root_review, root_plan, root_bodies, root_rng,
                                    plan["generation"] - 1) == captured)
            with tempfile.TemporaryDirectory(prefix="simumonde-triple-cut-") as work:
                result = apply(args, Path(work), plan, review, pair, bodies, prior, initial, rng, state)
    except (OSError, ValueError, KeyError, TypeError, RecursionError, subprocess.SubprocessError):
        parser.exit(2, "neutral three-member successor refused\n")
    sys.stdout.buffer.write(wire(result))


if __name__ == "__main__":
    main()
