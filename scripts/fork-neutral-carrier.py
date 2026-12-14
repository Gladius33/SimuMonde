#!/usr/bin/env python3
"""Stage one independent native continuation from a pinned received carrier."""
import argparse
import json
from contextlib import ExitStack
from pathlib import Path
import runpy
import subprocess
import sys
import tarfile
import tempfile

REOPEN = runpy.run_path(str(Path(__file__).with_name("reopen-neutral-successor-carrier.py")))
RECEIVE, JOINT, TWO, RNG, ROLES = (REOPEN[name] for name in ("RECEIVE", "JOINT", "TWO", "RNG", "ROLES"))
require, wire, sha = (RECEIVE[name] for name in ("require", "wire", "sha"))
STEP_SCHEMA = "simumonde-detached-carrier-fork-plan-v1"


def prepare(args):
    pins = {role: getattr(args, role + "_sha256") for role in ROLES}
    require(len(set(pins.values())) == 3 and all(RNG["SOURCE"]["digest"](p) for p in pins.values()))
    raw = JOINT["read"](args.carrier, RECEIVE["MAX_CARRIER"])
    JOINT["exact_pin"](raw, args.carrier_sha256)
    parts, lineage, manifest = RECEIVE["decode_member_set"](raw, args.successor_sha256)
    require(lineage["generation"] < JOINT["MAX_GENERATION"])
    plan = {"schema": STEP_SCHEMA, "parent_carrier_sha256": args.carrier_sha256,
            "parent_successor_sha256": args.successor_sha256, "parent_lineage": lineage,
            "parent_members": manifest, "operators": pins,
            "next_generation": lineage["generation"] + 1,
            "local_fork_only": True, "shared_live_state": False, "world_state_migrated": False}
    return plan, parts


def stage(args, plan, parts):
    """Advance scratch copies, preserving the original carrier and production lineage."""
    snapshot = REOPEN["readback"](args)
    require(snapshot["lineage"] == plan["parent_lineage"]
            and snapshot["members"] == plan["parent_members"]
            and snapshot["operators"] == plan["operators"])
    layout = plan["parent_lineage"]["regional_layout"]
    profile, _, places = TWO["TOOLS"]["PROFILES"][layout]
    geometry = profile.split("-")[1]
    generation = plan["next_generation"]
    shared = plan["parent_lineage"]["equal_elapsed_input_ms"] is not None
    key = "detached-" + sha(wire(plan))[:32]
    with tempfile.TemporaryDirectory(prefix="simumonde-carrier-fork-") as directory, ExitStack() as stack:
        root = Path(directory)
        native = {
            role: stack.enter_context(RNG["NATIVE"]["verified_linux_runner"](
                getattr(args, role + "_bin"), plan["operators"][role]))
            for role in ROLES
        }
        navigation, nav = TWO["stage_navigation"](native["navigation"], root,
                                                   parts["navigation"], key, geometry)
        admission, adm = TWO["stage_admission"](native["admission"], root, parts["admission"],
                                                 key, sorted((*places, "park")),
                                                 generation if shared else None)
        rng_path = root / "fork.rng"
        rng_path.write_bytes(parts["rng-scenario"])
        state = JOINT["step_rng"](native["scenario"], rng_path, generation)
        rng_bytes = JOINT["read"](rng_path, RNG["TOOLS"]["MAX_PART"])
        require(rng_bytes != parts["rng-scenario"])
        checked = REOPEN["checked"]
        receipt = json.loads(checked(native["scenario"](
            "verify-advance-receipt", rng_path, f"neutral-rng-joint-step-{generation:02}",
            str(RNG["STEP_MS"]))))
        require(receipt == {"schema": "simumonde-scenario-advance-receipt-v1", "matched": True}
                and JOINT["read"](rng_path, len(rng_bytes)) == rng_bytes)
    result = {"navigation": navigation, "admission": admission, "rng-scenario": rng_bytes}
    evidence = {"navigation": nav, "admission": adm,
                "rng_scenario": {"tick": generation, "rng_state": state, "receipt_matched": True}}
    return result, evidence


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("carrier", type=Path)
    for name in ("carrier", "successor", *ROLES):
        parser.add_argument("--" + name + "-sha256", required=True)
    for name in ROLES:
        parser.add_argument("--" + name + "-bin", type=Path)
    parser.add_argument("--expect-plan-sha256", help="stage only after matching the separately reviewed plan")
    args = parser.parse_args()
    try:
        plan, parts = prepare(args)
        bins = [getattr(args, name + "_bin") for name in ROLES]
        if args.expect_plan_sha256 is None:
            require(not any(bins))
            result = plan
        else:
            require(all(bins))
            JOINT["exact_pin"](wire(plan), args.expect_plan_sha256)
            outputs, evidence = stage(args, plan, parts)
            result = {"schema": "simumonde-detached-carrier-fork-preview-v1",
                      "plan_sha256": args.expect_plan_sha256, "evidence": evidence,
                      "output_sha256": {name: sha(body) for name, body in outputs.items()},
                      "published": False, "world_state_migrated": False}
    except (OSError, ValueError, KeyError, TypeError, RecursionError, tarfile.TarError,
            subprocess.SubprocessError):
        parser.exit(2, "detached neutral carrier fork refused\n")
    sys.stdout.buffer.write(wire(result))


if __name__ == "__main__":
    main()
