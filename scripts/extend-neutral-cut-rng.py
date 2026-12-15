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


def frozen_approval(args, work, prior):
    options = (args.frozen_export_plan, args.expect_frozen_export_plan_sha256,
               args.frozen_review, args.expect_frozen_review_sha256)
    if not any(item is not None for item in options):
        return None, args.source
    require(all(item is not None for item in options) and args.source_sha256 is not None
            and args.legacy_journal is args.capture_pins is args.legacy_compaction_intent
            is args.legacy_compaction_predecessor is None)
    frozen = runpy.run_path(str(HERE / "review-frozen-neutral-cut.py"))
    review = frozen["load_approved_review"](args.frozen_review, args.expect_frozen_review_sha256)
    frozen["bind_native_review"](review, prior)
    snapshot, pin = frozen["approved_snapshot"](args.source, args.frozen_export_plan,
                                                args.expect_frozen_export_plan_sha256)
    require(pin == args.source_sha256 == review["source_sha256"]
            and review["approved_export_plan_sha256"] == args.expect_frozen_export_plan_sha256)
    # Seed from the bytes independently approved here, not a second read of
    # a shared pathname. The native pair has already been decoded and bound.
    source = work / "approved-frozen-source.json"
    source.write_bytes(snapshot)
    return {"review_sha256": args.expect_frozen_review_sha256, "review": review}, source


def reviewed_inputs(args, work):
    base = read(args.cut, TOOLS["MAX_BUNDLE"])
    exact_pin(base, args.cut_sha256)
    require(SOURCE["digest"](args.scenario_sha256)
            and SOURCE["digest"](args.cut_review_sha256))
    prior_review, _ = RECEIVER["decode"](base, args.cut_sha256, args.cut_review_sha256)
    approval, source = frozen_approval(args, work, prior_review)
    step_plan = work / "one-draw.plan"
    step_plan.write_bytes(PLAN)
    options = TOOLS["source_options"](args)
    options["pins"] = options.pop("capture_pins")
    seed, _ = SEED["prepared"](source, **options, plan=step_plan,
                               plan_pin=sha(PLAN), tick=STEP_MS)
    projection = seed["projection"]
    require(projection["source"] == prior_review["navigation"]["source"]
            == prior_review["admission"]["source"]
            and projection["source"]["sha256"]["materialized"] == prior_review["source_sha256"]
            and projection["legacy_version"] == 3)
    report = {"schema": REVIEW, "cut_sha256": args.cut_sha256,
              "cut_review_sha256": args.cut_review_sha256, "source_sha256": prior_review["source_sha256"],
              "scenario_sha256": args.scenario_sha256, "plan_sha256": sha(PLAN), "step_input_ms": STEP_MS,
              "seed_plan": seed, "scope": "independent-rng-continuation-only", "world_state_migrated": False,
              "shared_live_state": False}
    if approval is not None:
        report["frozen_source_approval"] = approval
    return report, base, seed


def verify_rng(run, path, report, expected_bytes):
    with tempfile.TemporaryDirectory(prefix="simumonde-rng-reconstruct-") as work:
        root = Path(work)
        commands, reference = root / "exact.plan", root / "exact.checkpoint"
        commands.write_bytes(PLAN)
        initialized = run("init-rng-state", reference, str(STEP_MS),
                          str(report["seed_plan"]["projection"]["state"]), commands)
        require(initialized.returncode == 0 and not initialized.stderr)
        result = run("verify", path, reference)
    require(result.returncode == 0 and not result.stderr and 0 < len(result.stdout) <= 4096)
    checked = json.loads(result.stdout)
    require(checked["verified"] is True and checked["complete_clock_history"] is True
            and checked["retained_receipts"] == 0 and checked["exact_reference_match"] is True
            and checked["checkpoint_bytes"] == len(expected_bytes)
            and checked["state"] == {"tick_ms": STEP_MS, "tick": 0, "plan_length": 1, "next_instruction": 0,
                                     "registers": ["0"] * 4, "rng_state": report["seed_plan"]["projection"]["state"],
                                     "debt_ms": 0, "dropped_ms": 0}
            and read(path, TOOLS["MAX_PART"]) == expected_bytes)


def bundle(report, base, checkpoint):
    review_pin = sha(wire(report))
    header = wire({"schema": SCHEMA, "report": report, "report_sha256": review_pin,
                   "members": {"neutral_cut": {"sha256": sha(base), "size_bytes": len(base)},
                               "rng_scenario": {"sha256": sha(checkpoint), "size_bytes": len(checkpoint)}}})
    require(0 < len(base) <= TOOLS["MAX_BUNDLE"] and 0 < len(checkpoint) <= TOOLS["MAX_PART"]
            and 0 < len(header) <= TOOLS["MAX_HEADER"])
    return MAGIC + LENGTHS.pack(len(header), len(base), len(checkpoint)) + header + base + checkpoint


def stage(args, work, report, base, seed):
    stage_file = work / "rng.checkpoint"
    SEED["publish"](seed, PLAN, args.scenario_bin, args.scenario_sha256, stage_file, sha(wire(seed)))
    body = read(stage_file, TOOLS["MAX_PART"])
    with NATIVE["verified_linux_runner"](args.scenario_bin, args.scenario_sha256) as run:
        verify_rng(run, stage_file, report, body)
    return bundle(report, base, body)


def decode(raw, envelope_pin, report_pin):
    exact_pin(raw, envelope_pin)
    offset = len(MAGIC) + LENGTHS.size
    require(raw.startswith(MAGIC) and offset <= len(raw) <= MAX)
    h, base_len, rng_len = LENGTHS.unpack_from(raw, len(MAGIC))
    require(0 < h <= TOOLS["MAX_HEADER"] and 0 < base_len <= TOOLS["MAX_BUNDLE"]
            and 0 < rng_len <= TOOLS["MAX_PART"] and offset + h + base_len + rng_len == len(raw))
    raw_header = raw[offset:offset+h]
    header = json.loads(raw_header.decode("ascii"))
    report = header["report"]
    exact_pin(wire(report), report_pin)
    start = offset + h
    base = raw[start:start+base_len]
    checkpoint = raw[start+base_len:]
    prior, _ = RECEIVER["decode"](base, report["cut_sha256"], report["cut_review_sha256"])
    fields = set(report) - {"frozen_source_approval"}
    require(fields == {"schema", "cut_sha256", "cut_review_sha256", "source_sha256", "scenario_sha256",
                            "plan_sha256", "step_input_ms", "seed_plan", "scope",
                            "world_state_migrated", "shared_live_state"}
            and report["schema"] == REVIEW and SOURCE["digest"](report["scenario_sha256"])
            and report["source_sha256"] == prior["source_sha256"]
            and report["scope"] == "independent-rng-continuation-only"
            and report["plan_sha256"] == sha(PLAN) and report["step_input_ms"] == STEP_MS
            and report["world_state_migrated"] is False and report["shared_live_state"] is False)
    if "frozen_source_approval" in report:
        approval = report["frozen_source_approval"]
        require(type(approval) is dict and approval.keys() == {"review_sha256", "review"})
        exact_pin(wire(approval["review"]), approval["review_sha256"])
        frozen = runpy.run_path(str(HERE / "review-frozen-neutral-cut.py"))
        review = frozen["validate_approved_review"](approval["review"])
        frozen["bind_native_review"](review, prior)
    seed = report["seed_plan"]
    src = seed["projection"]
    require(set(seed) == {"schema", "scope", "tick_ms", "plan_sha256", "projection"}
            and seed["schema"] == "simumonde-scenario-rng-seed-plan-v1"
            and seed["scope"] == "fresh-neutral-scenario-rng-only"
            and seed["tick_ms"] == STEP_MS and seed["plan_sha256"] == sha(PLAN)
            and set(src) == {"schema", "state", "legacy_version", "source"}
            and src["schema"] == "simumonde-legacy-rng-source-v1" and src["legacy_version"] == 3
            and src["source"] == prior["navigation"]["source"] == prior["admission"]["source"]
            and type(src["state"]) is int and 0 < src["state"] <= 0xffffffff
            and bundle(report, base, checkpoint) == raw)
    return report, base, checkpoint


PublicationUncertain = NATIVE["PublicationUncertain"]


def emit(path, body):
    NATIVE["publish_exact_neutral_file"](path, body, staging_prefix=".neutral-cut-rng-")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="action", required=True)
    for name in ("check", "publish"):
        p = sub.add_parser(name)
        p.add_argument("source", type=Path)
        p.add_argument("cut", type=Path)
        TOOLS["add_source_options"](p)
        for option in ("frozen-export-plan", "frozen-review"):
            p.add_argument("--" + option, type=Path)
            p.add_argument("--expect-" + option + "-sha256")
        for option in ("cut-sha256", "cut-review-sha256", "scenario-sha256"):
            p.add_argument("--" + option, required=True)
        if name == "publish":
            p.add_argument("--scenario-bin", required=True, type=Path)
            p.add_argument("--expect-overlay-plan-sha256", required=True)
            p.add_argument("destination", type=Path)
    p = sub.add_parser("receive")
    p.add_argument("overlay", type=Path)
    p.add_argument("--overlay-sha256", required=True)
    p.add_argument("--expect-overlay-plan-sha256", required=True)
    p.add_argument("--component", choices=("neutral-cut", "rng-scenario"), required=True)
    p.add_argument("--scenario-bin", type=Path)
    p.add_argument("destination", type=Path, nargs="?")
    p.add_argument("--verify-existing", type=Path)
    args = parser.parse_args()
    try:
        if args.action == "receive":
            require((args.destination is None) != (args.verify_existing is None))
            if args.verify_existing is not None:
                require(args.scenario_bin is None)
        if args.action != "check" and args.destination is not None:
            require(not os.path.lexists(args.destination))
        with tempfile.TemporaryDirectory(prefix="simumonde-cut-rng-work-") as temp:
            work = Path(temp)
            if args.action != "receive":
                report, cut, seed = reviewed_inputs(args, work)
                output = report
                if args.action == "publish":
                    exact_pin(wire(report), args.expect_overlay_plan_sha256)
                    raw = stage(args, work, report, cut, seed)
                    decode(raw, sha(raw), args.expect_overlay_plan_sha256)
                    emit(args.destination, raw)
                    output = {"schema": SCHEMA, "overlay_sha256": sha(raw),
                              "overlay_plan_sha256": args.expect_overlay_plan_sha256,
                              "published": True, "shared_live_state": False, "world_state_migrated": False}
            else:
                report, cut, rng = decode(read(args.overlay, MAX), args.overlay_sha256,
                                          args.expect_overlay_plan_sha256)
                chosen = cut if args.component == "neutral-cut" else rng
                output = {"schema": SCHEMA, "component": args.component, "component_sha256": sha(chosen),
                          "published": False, "shared_live_state": False, "world_state_migrated": False}
                if args.verify_existing is not None:
                    limit = TOOLS["MAX_BUNDLE"] if args.component == "neutral-cut" else TOOLS["MAX_PART"]
                    require(read(args.verify_existing, limit) == chosen)
                    output.update(existing_output_matches=True, native_executed=False)
                else:
                    require((args.scenario_bin is None) == (args.component == "neutral-cut"))
                    if args.scenario_bin is not None:
                        staged = work / "exact.scenario"
                        staged.write_bytes(chosen)
                        with NATIVE["verified_linux_runner"](args.scenario_bin, report["scenario_sha256"]) as run:
                            verify_rng(run, staged, report, chosen)
                    emit(args.destination, chosen)
                    output["published"] = True
    except PublicationUncertain:
        parser.exit(3, "neutral publication may already exist; inspect the destination without replay\n")
    except (OSError, ValueError, KeyError, TypeError, RecursionError, subprocess.SubprocessError):
        parser.exit(2, "neutral cut RNG overlay refused\n")
    sys.stdout.buffer.write(wire(output))


if __name__ == "__main__":
    main()
