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


def checked(result):
    require(result.returncode == 0 and not result.stderr and 0 < len(result.stdout) <= 1024 * 1024)
    return result.stdout


def nav_status(raw):
    lines = raw.decode("ascii").splitlines()
    require(len(lines) > 2 and lines[0] == "scope\tlegacy-base-navigation-cut")
    row = lines[1].split("\t")
    require(len(row) == 11 and row[:2] == ["cut", "base"] and row[6] == "0")
    count, tick = int(row[2]), int(row[5])
    require(0 < count <= 1024 and 0 <= tick < (1 << 53))
    return count, row[3], tick


def stage_navigation(run, root, body, key):
    path = root / "navigation.seed"
    path.write_bytes(body)
    old = nav_status(checked(run("status", path)))
    require(read_bounded(path, TOOLS["MAX_PART"]) == body)
    receipt, rest = checked(run("advance", path, key, str(ELAPSED["navigation"]))).split(b"\n", 1)
    target = nav_status(rest)
    require(target == (*old[:2], old[2] + 1)
            and receipt == f"receipt\tapplied\t{target[2]}\t1".encode("ascii"))
    published = read_bounded(path, TOOLS["MAX_PART"])
    require(published != body and checked(run("status", path)) == rest)
    inspected = json.loads(checked(run("receipt-check", "base", path, key, str(ELAPSED["navigation"]))))
    require(inspected == {"scope": "historical-navigation-advance-receipt-v2",
                          "outcome": "matched", "world_tick": target[2], "ticks": 1}
            and read_bounded(path, TOOLS["MAX_PART"]) == published)
    return published, {"population": target[0], "from_tick": old[2], "to_tick": target[2]}


def stage_admission(run, root, body, key):
    path, destination = root / "admission.bundle", root / "admission.next"
    path.write_bytes(body)
    old = json.loads(checked(run("bundle-catalogue-json", path)))
    require(old["schema"] == "simumonde-neutral-clocked-place-catalogue-json-v1"
            and len(old["places"]) == 6 and type(old["revision"]) is int and type(old["ticks"]) is int
            and min(old["revision"], old["ticks"]) >= 0)
    arguments = (key, str(old["revision"]), str(ELAPSED["admission"]), "running")
    forecast = json.loads(checked(run("bundle-preview-advance", path, *arguments)))
    counters = {"receipt_revision": old["revision"] + 1, "receipt_ticks": old["ticks"] + 1,
                "receipt_batch": 1}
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
            and target["ticks"] == counters["receipt_ticks"] and len(target["places"]) == 6
            and read_bounded(path, TOOLS["MAX_PART"]) == body
            and read_bounded(destination, TOOLS["MAX_PART"]) == published and published != body)
    return published, {"from_tick": old["ticks"], "to_tick": target["ticks"],
                       "from_revision": old["revision"], "to_revision": target["revision"]}


def stage(args, plan, bodies):
    key = "cut-" + sha(wire(plan))[:32]
    out, evidence = {}, {}
    with tempfile.TemporaryDirectory(prefix="simumonde-neutral-step-") as work, \
            NATIVE["verified_linux_runner"](args.navigation_bin, plan["operators"]["navigation"]) as nav, \
            NATIVE["verified_linux_runner"](args.admission_bin, plan["operators"]["admission"]) as adm:
        out["navigation"], evidence["navigation"] = stage_navigation(nav, Path(work), bodies["navigation"], key)
        out["admission"], evidence["admission"] = stage_admission(adm, Path(work), bodies["admission"], key)
    return out, evidence
