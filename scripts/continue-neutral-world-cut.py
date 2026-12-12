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
SHARED_ELAPSED = {"navigation": 100, "admission": 100}


def read_bounded(path, limit=MAX):
    return READER["regular_input"](path, "neutral cut step", limit=limit)[0]


def member_receipts(bodies):
    return {k: {"size_bytes": len(bodies[k]), "sha256": sha(bodies[k])} for k in KINDS}


def next_plan(parent, origin, generation, bodies, operators, shared=False, layout=TOOLS["LAYOUT"], *, resume=False):
    """Describe the exact intended input, without loading a native runner."""
    require(type(generation) is int and 0 <= generation < 65535 and layout in TOOLS["PROFILES"])
    regional = {"regional_layout": layout} if layout != TOOLS["LAYOUT"] else {}
    require(type(resume) is bool and (not resume or generation == 0))
    restart = {"resume_paused_navigation": True} if resume else {}
    return {
        "schema": PLAN,
        "parent_sha256": parent,
        "original_review_sha256": origin,
        "generation": generation + 1,
        "members": member_receipts(bodies),
        "operators": operators,
        "elapsed_input_ms_per_operator": SHARED_ELAPSED if shared else ELAPSED,
        "shared_live_state": False,
        "world_state_migrated": False,
        **regional,
        **restart,
    }


def initial_state(args, raw, operators):
    review, bodies = RECEIVE["decode"](raw, args.parent_sha256, args.original_review_sha256)
    require(all(operators[k] == review[k]["native_sha256"] for k in KINDS))
    plan = next_plan(args.parent_sha256, args.original_review_sha256, 0, bodies, operators,
                     getattr(args, "same_elapsed", False), review.get("layout", TOOLS["LAYOUT"]),
                     resume=getattr(args, "resume_paused_navigation", False))
    return plan, bodies, review


def initial(args, raw, operators):
    # The RNG overlay still uses the two-member no-execution planning API.
    plan, bodies, _ = initial_state(args, raw, operators)
    return plan, bodies


def verify_initial_members(args, plan, bodies, review):
    """Both typed inputs must reopen at the approved common instant."""
    require(plan["generation"] == 1 and sha(wire(review)) == plan["original_review_sha256"])
    require(member_receipts(bodies) == plan["members"])
    with tempfile.TemporaryDirectory(prefix="simumonde-initial-input-review-") as directory:
        root = Path(directory)
        for k in KINDS:
            stage = root / (k + ".candidate")
            stage.write_bytes(bodies[k])
            require(plan["operators"][k] == review[k]["native_sha256"])
            with NATIVE["verified_linux_runner"](getattr(args, k + "_bin"), plan["operators"][k]) as run:
                TOOLS["initial_component_clock"](run, stage, k, review, root)
            require(read_bounded(stage, TOOLS["MAX_PART"]) == bodies[k])


def checked(result):
    require(result.returncode == 0 and not result.stderr and 0 < len(result.stdout) <= 1024 * 1024)
    return result.stdout


def nav_status(raw, geometry, *, paused=False):
    lines = raw.decode("ascii").splitlines()
    require(len(lines) > 2 and lines[0] == f"scope\tlegacy-{geometry}-navigation-cut")
    row = lines[1].split("\t")
    require(len(row) == 11 and row[:2] == ["cut", geometry] and row[6] == str(int(paused)))
    count, tick = int(row[2]), int(row[5])
    require(0 < count <= TOOLS["MAX_NAVIGATION_POPULATION"] and 0 <= tick < (1 << 53))
    return count, row[3], tick


def verified_resume(run, path, key, geometry, paused_status):
    """Clear a reviewed pause without advancing or altering the native cut."""
    resume_key = key + "-resume"
    acted = json.loads(checked(run("set-paused", geometry, path, resume_key, "resume")))
    require(acted == {"scope": "historical-navigation-pause-command-v1", "outcome": "applied",
                      "recorded_paused": False, "current_paused": False})
    lines = paused_status.split(b"\n", 2)
    row = lines[1].split(b"\t")
    row[6] = b"0"
    expected = b"\n".join((lines[0], b"\t".join(row), lines[2]))
    require(checked(run("status", path)) == expected)
    require(resume_receipt(run, path, resume_key, geometry))


def resume_receipt(run, path, resume_key, geometry):
    origin = read_bounded(path, TOOLS["MAX_PART"])
    seen = json.loads(checked(run("pause-receipt", geometry, path, resume_key, "resume")))
    return (seen == {"scope": "historical-navigation-pause-receipt-v1", "outcome": "matched",
                     "recorded_paused": False}
            and read_bounded(path, TOOLS["MAX_PART"]) == origin)


def stage_navigation(run, root, body, key, geometry, *, resume=False):
    path = root / "navigation.seed"
    path.write_bytes(body)
    prior_status = checked(run("status", path))
    old = nav_status(prior_status, geometry, paused=resume)
    require(read_bounded(path, TOOLS["MAX_PART"]) == body)
    if resume:
        verified_resume(run, path, key, geometry, prior_status)
    receipt, rest = checked(run("advance", path, key, str(ELAPSED["navigation"]))).split(b"\n", 1)
    target = nav_status(rest, geometry)
    require(target == (*old[:2], old[2] + 1)
            and receipt == f"receipt\tapplied\t{target[2]}\t1".encode("ascii"))
    published = read_bounded(path, TOOLS["MAX_PART"])
    require(published != body and checked(run("status", path)) == rest)
    inspected = json.loads(checked(run("receipt-check", geometry, path, key, str(ELAPSED["navigation"]))))
    require(inspected == {"scope": "historical-navigation-advance-receipt-v2",
                          "outcome": "matched", "world_tick": target[2], "ticks": 1}
            and read_bounded(path, TOOLS["MAX_PART"]) == published)
    if resume:
        require(resume_receipt(run, path, key + "-resume", geometry))
    evidence = {"population": target[0], "from_tick": old[2], "to_tick": target[2]}
    if resume:
        evidence["explicit_resume_receipt"] = "matched"
    return published, evidence


def debt_for(count):
    return count // 10, (count % 10) * 100


def inspect_admission_clock(run, bundle, path, revision, tick, debt):
    restored = run("bundle-restore-clock", bundle, path)
    require(not restored.returncode and not restored.stderr and not restored.stdout)
    rows = checked(run("clock-status", path)).decode("ascii").splitlines()
    require(len(rows) > 2 and rows[0] == "scope\tneutral-clocked-admission-map")
    fields = rows[1].split("\t")
    require(len(fields) == 5 and fields[:4] == ["clock", str(revision), str(tick), str(debt)])


def stage_admission(run, root, body, key, expected_places, generation=None):
    path, destination = root / "admission.bundle", root / "admission.next"
    path.write_bytes(body)
    old = json.loads(checked(run("bundle-catalogue-json", path)))
    require(old["schema"] == "simumonde-neutral-clocked-place-catalogue-json-v1"
            and [r["id"] for r in old["places"]] == expected_places
            and type(old["revision"]) is int and type(old["ticks"]) is int
            and min(old["revision"], old["ticks"]) >= 0)
    debt = {}
    batch = 1
    elapsed = ELAPSED["admission"]
    if generation is not None:
        elapsed = SHARED_ELAPSED["admission"]
        prior_tick, prior_debt = debt_for(generation - 1)
        next_tick, next_debt = debt_for(generation)
        require(old["revision"] == generation - 1 and old["ticks"] == prior_tick)
        inspect_admission_clock(run, path, root / "admission.before.clock",
                                old["revision"], prior_tick, prior_debt)
        debt = {"from_debt_ms": prior_debt, "to_debt_ms": next_debt}
        batch = next_tick - prior_tick
    arguments = (key, str(old["revision"]), str(elapsed), "running")
    forecast = json.loads(checked(run("bundle-preview-advance", path, *arguments)))
    counters = {"receipt_revision": old["revision"] + 1, "receipt_ticks": old["ticks"] + batch,
                "receipt_batch": batch}
    require(forecast["scope"] == "neutral-registry-bundle-preview-v1"
            and forecast["outcome"] == "would-apply" and forecast["published"] is False
            and forecast["source_revision"] == old["revision"]
            and all(forecast[k] == v for k, v in counters.items()))
    observed = json.loads(checked(run("bundle-fork-advance", path, destination, *arguments)))
    require(observed == {"scope": "neutral-registry-bundle-fork-v1",
                         "outcome": "applied", "published": True, **counters})
    published = read_bounded(destination, TOOLS["MAX_PART"])
    target = json.loads(checked(run("bundle-catalogue-json", destination)))
    require(target == forecast["catalogue"] and target["schema"] == old["schema"]
            and target["revision"] == counters["receipt_revision"]
            and target["ticks"] == counters["receipt_ticks"]
            and [r["id"] for r in target["places"]] == expected_places
            and read_bounded(path, TOOLS["MAX_PART"]) == body
            and read_bounded(destination, TOOLS["MAX_PART"]) == published and published != body)
    if generation is not None:
        inspect_admission_clock(run, destination, root / "admission.after.clock",
                                target["revision"], target["ticks"], debt["to_debt_ms"])
    return published, {"from_tick": old["ticks"], "to_tick": target["ticks"],
                       "from_revision": old["revision"], "to_revision": target["revision"], **debt}


def stage(args, plan, bodies):
    key = "cut-" + sha(wire(plan))[:32]
    elapsed = plan["elapsed_input_ms_per_operator"]
    require(elapsed in (ELAPSED, SHARED_ELAPSED))
    generation = plan["generation"] if elapsed == SHARED_ELAPSED else None
    profile, _, places = TOOLS["PROFILES"][plan.get("regional_layout", TOOLS["LAYOUT"])]
    geometry = profile.split("-")[1]
    expected_places = sorted((*places, "park"))
    out, evidence = {}, {}
    with tempfile.TemporaryDirectory(prefix="simumonde-neutral-step-") as work, \
            NATIVE["verified_linux_runner"](args.navigation_bin, plan["operators"]["navigation"]) as nav, \
            NATIVE["verified_linux_runner"](args.admission_bin, plan["operators"]["admission"]) as adm:
        out["navigation"], evidence["navigation"] = stage_navigation(
            nav, Path(work), bodies["navigation"], key, geometry,
            resume=plan.get("resume_paused_navigation", False))
        out["admission"], evidence["admission"] = stage_admission(adm, Path(work), bodies["admission"], key, expected_places, generation)
    return out, evidence


def encode(plan, bodies, evidence):
    header = wire({"schema": SCHEMA, "plan": plan, "plan_sha256": sha(wire(plan)),
                   "members": member_receipts(bodies), "independent_step_receipts": evidence})
    lengths = [len(bodies[k]) for k in KINDS]
    require(0 < len(header) <= TOOLS["MAX_HEADER"]
            and all(0 < v <= TOOLS["MAX_PART"] for v in lengths))
    return MAGIC + PATTERN.pack(len(header), *lengths) + header + b"".join(bodies[k] for k in KINDS)


def decode_successor(raw, origin, operators):
    offset = len(MAGIC) + PATTERN.size
    require(offset <= len(raw) <= MAX and raw.startswith(MAGIC))
    h, n, a = PATTERN.unpack_from(raw, len(MAGIC))
    require(0 < h <= TOOLS["MAX_HEADER"] and all(0 < size <= TOOLS["MAX_PART"] for size in (n, a))
            and offset + h + n + a == len(raw))
    raw_header = raw[offset:offset+h]
    header = json.loads(raw_header.decode("ascii"))
    at = offset + h
    bodies = {"navigation": raw[at:at+n], "admission": raw[at+n:]}
    plan = header["plan"]
    require(type(plan["generation"]) is int and 1 <= plan["generation"] <= 65535
            and READER["digest"](plan["parent_sha256"]))
    layout = plan.get("regional_layout", TOOLS["LAYOUT"])
    require("regional_layout" not in plan or layout == TOOLS["EAST_LAYOUT"])
    resume = "resume_paused_navigation" in plan
    require(not resume or (plan["resume_paused_navigation"] is True and plan["generation"] == 1))
    plan_keys = set(next_plan(plan["parent_sha256"], origin, 0, bodies, operators,
                              layout=layout, resume=resume))
    require(set(plan) == plan_keys and plan["original_review_sha256"] == origin
            and plan["operators"] == operators and plan["schema"] == PLAN
            and plan["world_state_migrated"] is False and plan["shared_live_state"] is False
            and plan["elapsed_input_ms_per_operator"] in (ELAPSED, SHARED_ELAPSED)
            and all(type(v) is int for v in plan["elapsed_input_ms_per_operator"].values())
            and set(plan["members"]) == set(KINDS))
    for k in KINDS:
        row = plan["members"][k]
        require(set(row) == {"size_bytes", "sha256"} and READER["digest"](row["sha256"])
                and type(row["size_bytes"]) is int and 0 < row["size_bytes"] <= TOOLS["MAX_PART"])
    evidence = header["independent_step_receipts"]
    require(set(evidence) == set(KINDS))
    nav, admission = evidence["navigation"], evidence["admission"]
    counters = {"population", "from_tick", "to_tick"}
    require(set(nav) == counters | ({"explicit_resume_receipt"} if resume else set())
            and all(type(nav[k]) is int and 0 <= nav[k] < (1 << 53) for k in counters)
            and (not resume or nav["explicit_resume_receipt"] == "matched")
            and nav["to_tick"] == nav["from_tick"] + 1)
    if plan["elapsed_input_ms_per_operator"] == SHARED_ELAPSED:
        generation = plan["generation"]
        prior_tick, prior_debt = debt_for(generation - 1)
        next_tick, next_debt = debt_for(generation)
        expected = {"from_tick": prior_tick, "to_tick": next_tick,
                    "from_revision": generation - 1, "to_revision": generation,
                    "from_debt_ms": prior_debt, "to_debt_ms": next_debt}
        require(all(type(v) is int for v in admission.values()) and admission == expected)
    else:
        require(set(admission) == {"from_tick", "to_tick", "from_revision", "to_revision"}
                and all(type(v) is int and 0 <= v < (1 << 53) for v in admission.values())
                and admission["to_tick"] == admission["from_tick"] + 1
                and admission["to_revision"] == admission["from_revision"] + 1)
    require(0 < evidence["navigation"]["population"] <= TOOLS["MAX_NAVIGATION_POPULATION"]
            and encode(plan, bodies, evidence) == raw)
    return plan, bodies, evidence


def load_parent(args):
    raw = read_bounded(args.parent)
    require(hmac.compare_digest(sha(raw), args.parent_sha256))
    operators = {k: getattr(args, k + "_sha256") for k in KINDS}
    require(all(READER["digest"](pin) for pin in
                (args.parent_sha256, args.original_review_sha256, *operators.values())))
    if not raw.startswith(MAGIC):
        plan, bodies, review = initial_state(args, raw, operators)
        return plan, bodies, None, review
    require(not args.resume_paused_navigation)
    plan, bodies, prior = decode_successor(raw, args.original_review_sha256, operators)
    elapsed = SHARED_ELAPSED if args.same_elapsed else ELAPSED
    require(plan["elapsed_input_ms_per_operator"] == elapsed)
    return (next_plan(args.parent_sha256, args.original_review_sha256, plan["generation"], bodies,
                      operators, args.same_elapsed, plan.get("regional_layout", TOOLS["LAYOUT"])), bodies, prior, None)


def verified_step(args, plan, bodies, prior):
    out, evidence = stage(args, plan, bodies)
    if prior is not None:
        for component, counter in (("navigation", "tick"), ("admission", "tick"),
                                   ("admission", "revision")):
            require(prior[component]["to_" + counter] == evidence[component]["from_" + counter])
        require(prior["navigation"]["population"] == evidence["navigation"]["population"])
    wrapped = encode(plan, out, evidence)
    require(decode_successor(wrapped, plan["original_review_sha256"], plan["operators"])
            == (plan, out, evidence))
    return wrapped, out, evidence


def batch_plan(first, count):
    require(type(count) is int and 2 <= count <= 4 and first["generation"] + count - 1 <= 65535)
    return {
        "schema": "simumonde-neutral-world-cut-batch-plan-v1",
        "first": first,
        "count": count,
        "final_generation": first["generation"] + count - 1,
        "publish_only_final": True,
        "shared_live_state": False,
        "world_state_migrated": False,
    }


def verified_batch(args, authorization, bodies, prior):
    plan = authorization["first"]
    frontier = []
    for index in range(authorization["count"]):
        wrapped, bodies, prior = verified_step(args, plan, bodies, prior)
        pin = sha(wrapped)
        frontier.append({"generation": plan["generation"], "sha256": pin,
                         "independent_step_receipts": prior})
        if index + 1 < authorization["count"]:
            plan = next_plan(pin, plan["original_review_sha256"], plan["generation"],
                             bodies, plan["operators"],
                             plan["elapsed_input_ms_per_operator"] == SHARED_ELAPSED,
                             plan.get("regional_layout", TOOLS["LAYOUT"]))
    require(plan["generation"] == authorization["final_generation"])
    return wrapped, frontier


def publish_successor(destination, payload):
    NATIVE["publish_exact_neutral_file"](destination, payload, staging_prefix=".neutral-cut-step-")



def inspect_existing_successor(path, expected, origin, operators):
    require(all(READER["digest"](pin) for pin in (expected, origin, *operators.values())))
    raw = read_bounded(path)
    require(hmac.compare_digest(sha(raw), expected))
    plan, bodies, evidence = decode_successor(raw, origin, operators)
    return {
        "schema": "simumonde-verified-neutral-pair-file-v1",
        "successor_sha256": expected,
        "original_review_sha256": origin,
        "parent_sha256": plan["parent_sha256"],
        "last_plan_sha256": sha(wire(plan)),
        "generation": plan["generation"],
        "members": member_receipts(bodies),
        "independent_step_receipts": evidence,
        "published": False,
        "replayed": False,
        "shared_live_state": False,
        "world_state_migrated": False,
    }


def inspect_main(argv):
    parser = argparse.ArgumentParser(description="Check existing pair bytes without running native code.")
    parser.add_argument("successor", type=Path)
    parser.add_argument("--successor-sha256", required=True)
    parser.add_argument("--original-review-sha256", required=True)
    for k in KINDS:
        parser.add_argument(f"--{k}-sha256", required=True)
    args = parser.parse_args(argv)
    try:
        operators = {k: getattr(args, k + "_sha256") for k in KINDS}
        result = inspect_existing_successor(args.successor, args.successor_sha256,
                                            args.original_review_sha256, operators)
    except (OSError, ValueError, TypeError, KeyError, AttributeError, RecursionError):
        parser.exit(2, "existing neutral successor refused\n")
    sys.stdout.buffer.write(wire(result))



def main():
    if sys.argv[1:2] == ["--inspect-existing"]:
        return inspect_main(sys.argv[2:])
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("parent", type=Path)
    parser.add_argument("--parent-sha256", required=True)
    parser.add_argument("--original-review-sha256", required=True)
    for k in KINDS:
        parser.add_argument(f"--{k}-sha256", required=True)
        parser.add_argument(f"--{k}-bin", type=Path)
    parser.add_argument("--expect-plan-sha256")
    parser.add_argument("--same-elapsed", action="store_true")
    parser.add_argument("--resume-paused-navigation", action="store_true",
                        help="Require a paused original; record an explicit resume before the first tick")
    parser.add_argument("--steps", type=int, choices=range(1, 5), default=1,
                        help="Stage up to four intervals and publish only the final successor")
    parser.add_argument("--publish", type=Path)
    args = parser.parse_args()
    try:
        if args.publish is None:
            require(args.expect_plan_sha256 is None and all(getattr(args, k + "_bin") is None for k in KINDS))
        else:
            require(READER["digest"](args.expect_plan_sha256)
                    and all(getattr(args, k + "_bin") is not None for k in KINDS)
                    and not os.path.lexists(args.publish))
        plan, bodies, prior, initial_review = load_parent(args)
        reviewed = plan if args.steps == 1 else batch_plan(plan, args.steps)
        result = reviewed
        if args.publish is not None:
            require(hmac.compare_digest(sha(wire(reviewed)), args.expect_plan_sha256))
            if initial_review is not None:
                # Check both components before even staging the first step,
                # regardless of whether one or several intervals were approved.
                verify_initial_members(args, plan, bodies, initial_review)
            if args.steps == 1:
                wrap, _, evidence = verified_step(args, plan, bodies, prior)
                result = {"schema": SCHEMA, "published": True, "successor_sha256": sha(wrap),
                          "plan_sha256": args.expect_plan_sha256, "generation": plan["generation"],
                          "independent_step_receipts": evidence, "shared_live_state": False,
                          "world_state_migrated": False}
            else:
                wrap, frontier = verified_batch(args, reviewed, bodies, prior)
                result = {"schema": "simumonde-neutral-world-cut-batch-successor-v1",
                          "published": True, "published_count": 1, "successor_sha256": sha(wrap),
                          "plan_sha256": args.expect_plan_sha256, "final_generation": reviewed["final_generation"],
                          "frontier": frontier, "shared_live_state": False, "world_state_migrated": False}
            publish_successor(args.publish, wrap)
    except NATIVE["PublicationUncertain"]:
        parser.exit(3, f"neutral publication may already exist; expected successor SHA-256: {sha(wrap)}\n")
    except (OSError, ValueError, TypeError, KeyError, AttributeError, RecursionError, subprocess.SubprocessError):
        parser.exit(2, "neutral cut step refused\n")
    sys.stdout.buffer.write(wire(result))


if __name__ == "__main__":
    main()
