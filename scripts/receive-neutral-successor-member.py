#!/usr/bin/env python3
"""Verify one or both typed checkpoints in a pinned, already advanced neutral pair."""
import argparse
import hmac
import json
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
STEP = runpy.run_path(str(HERE / "continue-neutral-world-cut.py"))
TOOLS, NATIVE, READER = (STEP[key] for key in ("TOOLS", "NATIVE", "READER"))
sha, wire, require, checked = (STEP[key] for key in ("sha", "wire", "require", "checked"))


def verify_typed_member(plan, component, body, last, native_bin):
    """Check the retained receipt and frontier in a private, unmodified copy."""
    key = "cut-" + sha(wire(plan))[:32]
    profile, _, places = TOOLS["PROFILES"][plan.get("regional_layout", TOOLS["LAYOUT"])]
    with tempfile.TemporaryDirectory(prefix="simumonde-neutral-successor-receipt-") as work, \
            NATIVE["verified_linux_runner"](native_bin, plan["operators"][component]) as run:
        root = Path(work)
        stage = root / "member"
        stage.write_bytes(body)
        if component == "navigation":
            geometry = profile.split("-")[1]
            count, _, tick = STEP["nav_status"](checked(run("status", stage)), geometry)
            require((count, tick) == (last["population"], last["to_tick"]))
            seen = json.loads(checked(run("receipt-check", geometry, stage, key,
                                          str(plan["elapsed_input_ms_per_operator"][component]))))
            require(seen == {"scope": "historical-navigation-advance-receipt-v2",
                             "outcome": "matched", "world_tick": tick, "ticks": 1})
            if plan.get("resume_paused_navigation"):
                require(STEP["resume_receipt"](run, stage, key + "-resume", geometry))
        else:
            catalogue = json.loads(checked(run("bundle-catalogue-json", stage)))
            require(catalogue["schema"] == "simumonde-neutral-clocked-place-catalogue-json-v1"
                    and type(catalogue["revision"]) is int and type(catalogue["ticks"]) is int
                    and catalogue["revision"] == last["to_revision"]
                    and catalogue["ticks"] == last["to_tick"]
                    and [row["id"] for row in catalogue["places"]] == sorted((*places, "park")))
            clock = root / "readback.clock"
            STEP["inspect_admission_clock"](run, stage, clock, last["to_revision"],
                                            last["to_tick"], last.get("to_debt_ms", 0))
            elapsed = plan["elapsed_input_ms_per_operator"][component]
            query = ("SM-NEUTRAL-CLOCK-RECEIPT-QUERY-V1\n"
                     f"{key}\t{last['from_revision']}\t{elapsed}\trunning\n").encode("ascii")
            revision, tick = last["to_revision"], last["to_tick"]
            batch = tick - last["from_tick"]
            expected = (f"SM-NEUTRAL-CLOCK-RECEIPTS-V1\t{revision}\t{tick}\n"
                        f"receipt\t0\tmatched\t{revision}\t{tick}\t{batch}\n").encode("ascii")
            require(checked(run("clock-receipts", clock, input_bytes=query)) == expected)
        require(STEP["read_bounded"](stage, TOOLS["MAX_PART"]) == body)


def receive(args):
    operators = {k: getattr(args, k + "_sha256") for k in STEP["KINDS"]}
    require(all(READER["digest"](pin) for pin in
                (args.successor_sha256, args.original_review_sha256, *operators.values())))
    raw = STEP["read_bounded"](args.successor)
    require(hmac.compare_digest(sha(raw), args.successor_sha256))
    plan, bodies, evidence = STEP["decode_successor"](raw, args.original_review_sha256, operators)
    component = args.component
    body = bodies[component]
    if args.verify_existing is not None:
        require(STEP["read_bounded"](args.verify_existing, TOOLS["MAX_PART"]) == body)
    verify_typed_member(plan, component, body, evidence[component], args.native_bin)
    if args.verify_existing is not None:
        require(STEP["read_bounded"](args.verify_existing, TOOLS["MAX_PART"]) == body)
    if args.publish is not None:
        TOOLS["publish_new"](args.publish.absolute(), body)
    return {"schema": "simumonde-neutral-successor-member-receipt-v1",
            "component": component, "component_sha256": sha(body),
            "successor_sha256": args.successor_sha256, "parent_sha256": plan["parent_sha256"],
            "generation": plan["generation"], "original_review_sha256": args.original_review_sha256,
            "typed_readback_verified": True, "replayed": False,
            "published": args.publish is not None,
            "existing_component_verified": args.verify_existing is not None,
            "shared_live_state": False, "world_state_migrated": False}


def verify_both(args):
    """Do not acknowledge either member unless both readbacks match the same file."""
    operators = {k: getattr(args, k + "_sha256") for k in STEP["KINDS"]}
    require(all(READER["digest"](pin) for pin in
                (args.successor_sha256, args.original_review_sha256, *operators.values())))
    require(len(set(operators.values())) == len(STEP["KINDS"]))

    def read():
        return READER["regular_input"](args.successor, "neutral successor pair", limit=STEP["MAX"])

    raw, identity = read()
    require(hmac.compare_digest(sha(raw), args.successor_sha256))
    plan, bodies, evidence = STEP["decode_successor"](raw, args.original_review_sha256, operators)
    for k in STEP["KINDS"]:
        verify_typed_member(plan, k, bodies[k], evidence[k], getattr(args, k + "_bin"))
    require(read() == (raw, identity))
    return {
        "schema": "simumonde-neutral-successor-pair-verification-v1",
        "successor_sha256": args.successor_sha256,
        "original_review_sha256": args.original_review_sha256,
        "parent_sha256": plan["parent_sha256"],
        "last_plan_sha256": sha(wire(plan)),
        "generation": plan["generation"],
        "members": STEP["member_receipts"](bodies),
        "independent_step_receipts": evidence,
        "typed_readback_verified": True,
        "published": False,
        "replayed": False,
        "shared_live_state": False,
        "world_state_migrated": False,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("successor", type=Path)
    for pin in ("successor", "original-review", "navigation", "admission"):
        parser.add_argument(f"--{pin}-sha256", required=True)
    selection = parser.add_mutually_exclusive_group(required=True)
    selection.add_argument("--component", choices=STEP["KINDS"])
    selection.add_argument("--verify-both", action="store_true",
                           help="verify both native receipts and frontiers without publication")
    parser.add_argument("--native-bin", type=Path)
    for kind in STEP["KINDS"]:
        parser.add_argument(f"--{kind}-bin", type=Path)
    dest = parser.add_mutually_exclusive_group()
    dest.add_argument("--publish", type=Path)
    dest.add_argument("--verify-existing", type=Path)
    args = parser.parse_args()
    pair = [getattr(args, kind + "_bin") for kind in STEP["KINDS"]]
    if args.verify_both:
        if any(binary is None for binary in pair) or any(
                item is not None for item in (args.native_bin, args.publish, args.verify_existing)):
            parser.error("--verify-both requires both native binaries and no destination")
    elif args.native_bin is None or any(binary is not None for binary in pair):
        parser.error("--component requires only its own --native-bin")
    try:
        receipt = verify_both(args) if args.verify_both else receive(args)
    except TOOLS["NATIVE"]["PublicationUncertain"]:
        parser.exit(3, f"successor member acknowledgement uncertain; component={args.component} "
                       f"successor-sha256={args.successor_sha256}\n")
    except (OSError, ValueError, TypeError, KeyError, RecursionError, subprocess.SubprocessError):
        parser.exit(2, "neutral successor member refused\n")
    sys.stdout.buffer.write(wire(receipt))


if __name__ == "__main__":
    main()
