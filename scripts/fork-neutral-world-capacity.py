#!/usr/bin/env python3
"""Commit one named neutral capacity in both reviewed members, or neither."""
import argparse
from contextlib import contextmanager
import hmac
import json
import math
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
NATIVE = runpy.run_path(str(HERE / "pinned-native-publication.py"))
READER = runpy.run_path(str(HERE / "legacy-source-reader.py"))
sha, wire, require = (TOOLS[k] for k in ("sha", "wire", "require"))
KINDS = TOOLS["MEMBERS"]
EAST = TOOLS["EAST_LAYOUT"]
TARGET = "market-east"
SCHEMA = "simumonde-neutral-east-capacity-fork-v1"
PLAN_V1 = "simumonde-neutral-east-capacity-plan-v1"
PLAN_V2 = "simumonde-neutral-capacity-plan-v2"
SCHEMA_V2 = "simumonde-neutral-capacity-fork-v2"
MEMBER_V1 = "simumonde-neutral-east-capacity-member-v1"
MEMBER_V2 = "simumonde-neutral-capacity-member-v2"
MAGIC = b"SMCUTC01"
MAX = TOOLS["MAX_BUNDLE"]


def read(path, limit=MAX):
    return READER["regular_input"](path, "neutral capacity fork", limit=limit)[0]


def member_pins(bodies):
    return {name: {"sha256": sha(bodies[name]), "size_bytes": len(bodies[name])} for name in KINDS}


def number(value, maximum=(1 << 53) - 1):
    return type(value) is int and 0 <= value <= maximum


def continuation_plan(prior_successor, successor_sha256, plan):
    """Plan a normal paired step from one exact, already published capacity fork."""
    require(READER["digest"](successor_sha256)
            and hmac.compare_digest(sha(prior_successor), successor_sha256))
    bodies, proof = unpack(prior_successor, plan)
    step = runpy.run_path(str(HERE / "continue-neutral-world-cut.py"))
    continuation = step["next_plan"](successor_sha256, plan["review_sha256"], 0, bodies,
                                    plan["operators"], shared=False, layout=plan["layout"])
    require(continuation["generation"] == 1
            and continuation["members"] == member_pins(bodies))
    return continuation, bodies, proof



def select_policy(review, requested, target):
    layout = review.get("layout", TOOLS["LAYOUT"])
    require(layout in TOOLS["PROFILES"])
    if requested is None and target is None:
        require(layout == EAST)
        return EAST, TARGET, PLAN_V1
    require(requested == geometry(layout) and target in TOOLS["PROFILES"][layout][2])
    return layout, target, PLAN_V2


def contract_schema(plan, v1, v2):
    require(plan["schema"] in (PLAN_V1, PLAN_V2))
    return v1 if plan["schema"] == PLAN_V1 else v2


def edit_key(plan):
    prefix = contract_schema(plan, "east-cap-", "cut-cap-")
    return prefix + sha(wire(plan))[:32]


def plan_input(args):
    operators = {name: getattr(args, name + "_sha256") for name in KINDS}
    require(all(READER["digest"](pin) for pin in
                (*operators.values(), args.parent_sha256, args.review_sha256)))
    require(number(args.previous_capacity, (1 << 32) - 1)
            and number(args.capacity, (1 << 32) - 1)
            and args.previous_capacity != args.capacity)
    review, bodies = RECEIVE["decode"](read(args.parent), args.parent_sha256, args.review_sha256)
    layout, target, schema = select_policy(review, args.geometry, args.venue)
    require(not review.get("frozen_effective_capacity")
            and all(review[name]["native_sha256"] == operators[name] for name in KINDS))
    return {
        "schema": schema,
        "parent_sha256": args.parent_sha256,
        "review_sha256": args.review_sha256,
        "operators": operators,
        "input_members": member_pins(bodies),
        "layout": layout,
        "change": {"venue": target, "previous_capacity": args.previous_capacity, "capacity": args.capacity},
        "advances_time": False,
        "world_state_migrated": False,
    }, review, bodies


@contextmanager
def executors(args, plan):
    with NATIVE["verified_linux_runner"](args.navigation_bin, plan["operators"]["navigation"]) as nav, \
            NATIVE["verified_linux_runner"](args.admission_bin, plan["operators"]["admission"]) as adm, \
            tempfile.TemporaryDirectory(prefix="simumonde-capacity-fork-") as work:
        yield nav, adm, Path(work)


def check_run(result):
    require(result.returncode == 0 and not result.stderr and 0 < len(result.stdout) <= 1024 * 1024)
    return result.stdout


def geometry(layout):
    return "east" if layout == EAST else "base"


def navigation_report(run, path, metered, layout):
    region = geometry(layout)
    lines = check_run(run("admission-report", region, path, "0")).decode("ascii").splitlines()
    require(len(lines) == len(metered) + 2
            and lines[0] == f"scope\tneutral-historical-admission-report-v1\t{region}")
    prefix, tick, instant, threshold = lines[1].split("\t")
    tick, instant = int(tick), float(instant)
    require(prefix == "frontier" and number(tick) and math.isfinite(instant) and instant >= 0 and threshold == "0")
    rows = {}
    for line in lines[2:]:
        kind, name, occupants, limit, surplus, waiting, oldest, mean, overdue = line.split("\t")
        occupants, limit, surplus, waiting, overdue = map(int, (occupants, limit, surplus, waiting, overdue))
        age = [float(oldest), float(mean)]
        require(kind == "place" and name in metered and name not in rows
                and all(number(v, (1 << 32) - 1) for v in (occupants, limit, surplus, waiting, overdue))
                and surplus == max(0, occupants - limit) and overdue <= waiting
                and all(math.isfinite(v) and v >= 0 for v in age))
        rows[name] = (occupants, limit, surplus, waiting, *age, overdue)
    require(set(rows) == set(metered))
    return (tick, instant), rows


def unaffected_navigation(run, path, layout, target):
    lines = check_run(run("status", path)).decode("ascii").splitlines()
    require(len(lines) > 2 and lines[0] == f"scope\t{TOOLS['PROFILES'][layout][0]}")
    excluded = (f"limit\t{target}\t", f"wait\t{target}\t")
    return [line for line in lines if not line.startswith(excluded)]


def catalogue(run, path, metered):
    result = json.loads(check_run(run("bundle-catalogue-json", path)))
    require(set(result) == {"schema", "revision", "ticks", "places"}
            and result["schema"] == "simumonde-neutral-clocked-place-catalogue-json-v1"
            and number(result["revision"]) and number(result["ticks"])
            and [r["id"] for r in result["places"]] == sorted((*metered, "park")))
    for row in result["places"]:
        require(set(row) == {"id", "kind", "x", "y", "w", "h", "capacity"}
                and (row["capacity"] is None if row["id"] == "park"
                     else number(row["capacity"], (1 << 32) - 1)))
    return result


def same_capacity(rows, report):
    return {name: row[1] for name, row in rows.items()} == {
        r["id"]: r["capacity"] for r in report["places"] if r["capacity"] is not None
    }


def receipt(run, other, nav, adm, key, revision, cap, layout, target, *, replay=False):
    region = geometry(layout)
    a = json.loads(check_run(run("admission-capacity", region, nav, key, target, str(cap))))
    b = json.loads(check_run(other("bundle-fork-limit", adm[0], adm[1], key, str(revision), target, str(cap))))
    label = "replayed" if replay else "applied"
    require(set(a) == {"scope", "outcome", "geometry", "place", "limit", "world_tick"}
            and number(a["world_tick"])
            and a == {"scope": "historical-navigation-capacity-v1", "outcome": label,
                      "geometry": region, "place": target, "limit": cap, "world_tick": a["world_tick"]})
    require(set(b) == {"scope", "outcome", "published", "receipt_revision", "receipt_ticks"}
            and number(b["receipt_revision"]) and number(b["receipt_ticks"])
            and b["scope"] == "neutral-registry-bundle-limit-fork-v1" and b["outcome"] == label
            and b["published"] is (not replay) and b["receipt_revision"] == revision + 1)
    return {"navigation_tick": a["world_tick"], "admission_tick": b["receipt_ticks"],
            "admission_revision": b["receipt_revision"]}


def envelope(plan, bodies, evidence):
    header = wire({"schema": contract_schema(plan, SCHEMA, SCHEMA_V2), "plan": plan, "members": member_pins(bodies), "receipt": evidence})
    lengths = [len(bodies[name]) for name in KINDS]
    require(0 < len(header) <= TOOLS["MAX_HEADER"]
            and all(0 < size <= TOOLS["MAX_PART"] for size in lengths))
    return MAGIC + struct.pack("<III", len(header), *lengths) + header + b"".join(bodies[name] for name in KINDS)


def unpack(blob, plan):
    offset = len(MAGIC) + 12
    require(offset <= len(blob) <= MAX and blob.startswith(MAGIC))
    header, first, second = struct.unpack_from("<III", blob, len(MAGIC))
    require(0 < header <= TOOLS["MAX_HEADER"] and all(0 < v <= TOOLS["MAX_PART"] for v in (first, second))
            and offset + header + first + second == len(blob))
    record = json.loads(blob[offset:offset+header].decode("ascii"))
    at = offset + header
    bodies = {"navigation": blob[at:at+first], "admission": blob[at+first:]}
    evidence = record["receipt"]
    require(type(evidence) is dict
            and set(evidence) == {"navigation_tick", "admission_tick", "admission_revision"}
            and all(number(value) for value in evidence.values())
            and evidence["admission_revision"] == 1
            and record["plan"] == plan and blob == envelope(plan, bodies, evidence))
    return bodies, evidence


def replay(nav, adm, files, untouched, key, evidence, cap, meter, root, layout, target):
    absent = root / "no-replay-output"
    require(not os.path.lexists(absent))
    frontier, nav_rows = navigation_report(nav, files["navigation"], meter, layout)
    snapshot = catalogue(adm, files["admission"], meter)
    require(nav_rows[target][1] == cap and same_capacity(nav_rows, snapshot)
            and frontier[0] == evidence["navigation_tick"]
            and snapshot["ticks"] == evidence["admission_tick"]
            and snapshot["revision"] == evidence["admission_revision"] == 1
            and receipt(nav, adm, files["navigation"], (files["admission"], absent), key, 0,
                        cap, layout, target, replay=True) == evidence)
    require(not os.path.lexists(absent)
            and all(read(files[name], TOOLS["MAX_PART"]) == untouched[name] for name in KINDS))


def commit(args, plan, review, bodies):
    layout, target = plan["layout"], plan["change"]["venue"]
    _, metered = TOOLS["require_cut_layout"](review)
    wanted = plan["change"]["capacity"]
    key = edit_key(plan)
    with executors(args, plan) as (nav, adm, work):
        files = {name: work / (name + ".input") for name in KINDS}
        for name, runner in (("navigation", nav), ("admission", adm)):
            files[name].write_bytes(bodies[name])
            TOOLS["initial_component_clock"](runner, files[name], name, review, work)
            require(read(files[name], TOOLS["MAX_PART"]) == bodies[name])
        origin, old_nav = navigation_report(nav, files["navigation"], metered, layout)
        protected = unaffected_navigation(nav, files["navigation"], layout, target)
        old_admission = catalogue(adm, files["admission"], metered)
        require(old_admission["revision"] == 0 and old_admission["ticks"] == 0
                and old_nav[target][1] == plan["change"]["previous_capacity"]
                and same_capacity(old_nav, old_admission))
        fork = work / "admission.fork"
        proof = receipt(nav, adm, files["navigation"], (files["admission"], fork), key, 0, wanted, layout, target)
        require(proof == {"navigation_tick": origin[0], "admission_tick": 0, "admission_revision": 1})
        require(read(files["admission"], TOOLS["MAX_PART"]) == bodies["admission"])
        files["admission"] = fork
        final, changed = navigation_report(nav, files["navigation"], metered, layout)
        require(final == origin and unaffected_navigation(nav, files["navigation"], layout, target) == protected
                and all(changed[name] == old_nav[name] for name in metered if name != target))
        occupants, _, _, waiting, oldest, mean, overdue = old_nav[target]
        waiting_state = (waiting, oldest, mean, overdue) if wanted else (0, 0.0, 0.0, 0)
        require(changed[target] == (occupants, wanted, max(0, occupants-wanted), *waiting_state))
        expected_places = [row | {"capacity": wanted} if row["id"] == target else row
                           for row in old_admission["places"]]
        require(catalogue(adm, fork, metered) == old_admission | {"revision": 1, "places": expected_places})
        out = {name: read(files[name], TOOLS["MAX_PART"]) for name in KINDS}
        replay(nav, adm, files, out, key, proof, wanted, metered, work, layout, target)
    data = envelope(plan, out, proof)
    require(unpack(data, plan) == (out, proof))
    return data, out, proof


def advance_committed(args, policy, review, intended):
    """Continue an exact policy fork as an ordinary neutral-world pair."""
    step = runpy.run_path(str(HERE / "continue-neutral-world-cut.py"))
    continuation, bodies, prior = continuation_plan(
        read(args.successor), args.successor_sha256, policy)
    require(continuation == intended)
    _, meter = TOOLS["require_cut_layout"](review)
    layout, target = policy["layout"], policy["change"]["venue"]
    wanted = policy["change"]["capacity"]
    change_key = edit_key(policy)
    step_key = "cut-" + sha(wire(continuation))[:32]
    with executors(args, policy) as (nav, adm, work):
        inputs = {name: work / (name + ".approved") for name in KINDS}
        for name in KINDS:
            inputs[name].write_bytes(bodies[name])
        replay(nav, adm, inputs, bodies, change_key, prior, wanted, meter, work, layout, target)
        before_tick, before = navigation_report(nav, inputs["navigation"], meter, layout)
        stages = work / "stages"
        stages.mkdir(mode=0o700)
        moved, nav_proof = step["stage_navigation"](
            nav, stages, bodies["navigation"], step_key, geometry(layout))
        admitted, adm_proof = step["stage_admission"](
            adm, stages, bodies["admission"], step_key, sorted((*meter, "park")))
        require(nav_proof["from_tick"] == prior["navigation_tick"] == before_tick[0]
                and nav_proof["population"] == review["population"]
                and adm_proof["from_revision"] == prior["admission_revision"]
                and adm_proof["from_tick"] == prior["admission_tick"])
        out = {"navigation": moved, "admission": admitted}
        paths = {name: work / (name + ".advanced") for name in KINDS}
        for name in KINDS:
            paths[name].write_bytes(out[name])
        after_tick, after = navigation_report(nav, paths["navigation"], meter, layout)
        final = catalogue(adm, paths["admission"], meter)
        require(after_tick[0] == nav_proof["to_tick"]
                and final["ticks"] == adm_proof["to_tick"]
                and final["revision"] == adm_proof["to_revision"]
                and same_capacity(after, final)
                and all(before[name][1] == after[name][1] for name in meter)
                and after[target][1] == wanted
                and all(read(paths[name], TOOLS["MAX_PART"]) == out[name] for name in KINDS))
    evidence = {"navigation": nav_proof, "admission": adm_proof}
    packed = step["encode"](continuation, out, evidence)
    require(step["decode_successor"](packed, policy["review_sha256"], policy["operators"])
            == (continuation, out, evidence))
    return packed, out, evidence



def receive(args, plan, review):
    require(READER["digest"](args.successor_sha256))
    data = read(args.successor)
    require(hmac.compare_digest(sha(data), args.successor_sha256))
    bodies, proof = unpack(data, plan)
    _, metered = TOOLS["require_cut_layout"](review)
    key = edit_key(plan)
    with executors(args, plan) as (nav, adm, work):
        files = {name: work / (name + ".received") for name in KINDS}
        for name in KINDS:
            files[name].write_bytes(bodies[name])
        replay(nav, adm, files, bodies, key, proof, plan["change"]["capacity"], metered, work,
               plan["layout"], plan["change"]["venue"])
    return bodies[args.receive_component], proof


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("parent", type=Path)
    parser.add_argument("--parent-sha256", required=True)
    parser.add_argument("--review-sha256", required=True)
    parser.add_argument("--geometry", choices=("base", "east"))
    parser.add_argument("--venue", help="explicit place in the approved geometry")
    parser.add_argument("--previous-capacity", type=int, required=True)
    parser.add_argument("--capacity", type=int, required=True)
    for name in KINDS:
        parser.add_argument(f"--{name}-sha256", required=True)
        parser.add_argument(f"--{name}-bin", type=Path)
    parser.add_argument("--expect-plan-sha256")
    parser.add_argument("--publish", type=Path)
    parser.add_argument("--successor", type=Path)
    parser.add_argument("--successor-sha256")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--receive-component", choices=KINDS)
    mode.add_argument("--advance-after-capacity", action="store_true",
                      help="plan a paired elapsed-time step from the exact published capacity fork")
    args = parser.parse_args()
    try:
        receiving = args.receive_component is not None
        advancing = args.advance_after_capacity
        has_successor = receiving or advancing
        require((args.successor is not None) == has_successor
                and (args.successor_sha256 is not None) == has_successor)
        binaries = tuple(getattr(args, name + "_bin") for name in KINDS)
        plan, review, bodies = plan_input(args)
        result = plan
        if advancing:
            result, _, _ = continuation_plan(read(args.successor), args.successor_sha256, plan)
        if args.publish is None:
            require(not receiving and args.expect_plan_sha256 is None and all(b is None for b in binaries))
        else:
            approved = result
            require(not os.path.lexists(args.publish)
                    and all(b is not None for b in binaries)
                    and READER["digest"](args.expect_plan_sha256)
                    and hmac.compare_digest(args.expect_plan_sha256, sha(wire(approved))))
            if advancing:
                data, successor, receipt_data = advance_committed(args, plan, review, approved)
                result = {"schema": "simumonde-neutral-world-cut-successor-v1",
                          "published": True, "successor_sha256": sha(data),
                          "plan_sha256": args.expect_plan_sha256, "generation": approved["generation"],
                          "members": member_pins(successor), "capacity_fork_parent_sha256": args.successor_sha256,
                          "independent_step_receipts": receipt_data, "shared_live_state": False,
                          "world_state_migrated": False}
            elif receiving:
                data, receipt_data = receive(args, plan, review)
                result = {"schema": contract_schema(plan, MEMBER_V1, MEMBER_V2), "published": True,
                          "member": args.receive_component, "member_sha256": sha(data),
                          "successor_sha256": args.successor_sha256, "receipt": receipt_data}
            else:
                data, successor, receipt_data = commit(args, plan, review, bodies)
                result = {"schema": contract_schema(plan, SCHEMA, SCHEMA_V2), "published": True, "successor_sha256": sha(data),
                          "members": member_pins(successor), "receipt": receipt_data}
            NATIVE["publish_exact_neutral_file"](args.publish, data, staging_prefix=".simumonde-capacity-")
    except NATIVE["PublicationUncertain"]:
        parser.exit(3, f"capacity fork publication may already exist; expected SHA-256: {sha(data)}\n")
    except (OSError, ValueError, TypeError, KeyError, AttributeError, RecursionError, OverflowError,
            subprocess.SubprocessError):
        parser.exit(2, "neutral capacity fork refused\n")
    sys.stdout.buffer.write(wire(result))


if __name__ == "__main__":
    main()
