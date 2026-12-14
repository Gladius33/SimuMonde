#!/usr/bin/env python3
"""Stage one independent native continuation from a pinned received carrier."""
import argparse
import json
from contextlib import ExitStack
from pathlib import Path
import runpy
import struct
import subprocess
import sys
import tarfile
import tempfile

REOPEN = runpy.run_path(str(Path(__file__).with_name("reopen-neutral-successor-carrier.py")))
RECEIVE, JOINT, TWO, RNG, ROLES = (REOPEN[name] for name in ("RECEIVE", "JOINT", "TWO", "RNG", "ROLES"))
require, wire, sha = (RECEIVE[name] for name in ("require", "wire", "sha"))
STEP_SCHEMA = "simumonde-detached-carrier-fork-plan-v1"
MAGIC = b"SMFORK01"
MEMBERS = RECEIVE["KINDS"]
MAX_HEADER = 16 * 1024
MAX_PART = RNG["TOOLS"]["MAX_PART"]
MAX_FORK = len(MAGIC) + 16 + MAX_HEADER + 3 * MAX_PART


def package(plan, parts, evidence):
    require(set(parts) == set(MEMBERS))
    payloads = [parts[name] for name in MEMBERS]
    require(all(type(raw) is bytes and 0 < len(raw) <= MAX_PART for raw in payloads))
    header = {"schema": "simumonde-detached-neutral-fork-v1",
              "plan": plan, "evidence": evidence,
              "members": {name: sha(parts[name]) for name in MEMBERS}}
    encoded = wire(header)
    require(0 < len(encoded) <= MAX_HEADER)
    return MAGIC + struct.pack(">IIII", len(encoded), *map(len, payloads)) + encoded + b"".join(payloads)


def open_fork(raw, expected_pin):
    JOINT["exact_pin"](raw, expected_pin)
    prefix = len(MAGIC) + 16
    require(prefix <= len(raw) <= MAX_FORK and raw.startswith(MAGIC))
    header_size, *sizes = struct.unpack_from(">IIII", raw, len(MAGIC))
    require(0 < header_size <= MAX_HEADER and all(0 < n <= MAX_PART for n in sizes)
            and prefix + header_size + sum(sizes) == len(raw))
    end = prefix + header_size
    header = json.loads(raw[prefix:end])
    parts = {}
    for name, size in zip(MEMBERS, sizes):
        parts[name] = raw[end:end + size]
        end += size
    require(header["plan"]["schema"] == STEP_SCHEMA
            and header["plan"]["local_fork_only"] is True
            and header["plan"]["world_state_migrated"] is False
            and package(header["plan"], parts, header["evidence"]) == raw)
    return header, parts


def inspect_fork(argv):
    parser = argparse.ArgumentParser(description="Inspect one exact detached native fork.")
    parser.add_argument("fork", type=Path)
    parser.add_argument("--fork-sha256", required=True)
    parser.add_argument("--extract", choices=MEMBERS)
    output = parser.add_mutually_exclusive_group()
    output.add_argument("--destination", type=Path)
    output.add_argument("--verify-existing", type=Path)
    args = parser.parse_args(argv)
    require((args.extract is None) == (args.destination is None and args.verify_existing is None))
    header, parts = open_fork(JOINT["read"](args.fork, MAX_FORK), args.fork_sha256)
    if args.destination is not None:
        RNG["emit"](args.destination, parts[args.extract])
    if args.verify_existing is not None:
        RECEIVE["verify_existing_output"](args.verify_existing, parts[args.extract])
    return {"schema": "simumonde-detached-neutral-fork-inspection-v1",
            "fork_sha256": args.fork_sha256, "header": header,
            "extracted": args.extract if args.destination is not None else None,
            "existing_member_verified": args.extract if args.verify_existing is not None else None,
            "replayed": False, "world_state_migrated": False}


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
    if sys.argv[1:2] == ["--inspect-fork"]:
        try:
            result = inspect_fork(sys.argv[2:])
        except RNG["PublicationUncertain"]:
            print("detached output may exist; verify its exact bytes before retrying", file=sys.stderr)
            raise SystemExit(3)
        except (OSError, ValueError, KeyError, TypeError, RecursionError, struct.error):
            print("detached neutral fork inspection refused", file=sys.stderr)
            raise SystemExit(2)
        sys.stdout.buffer.write(wire(result))
        return
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("carrier", type=Path)
    for name in ("carrier", "successor", *ROLES):
        parser.add_argument("--" + name + "-sha256", required=True)
    for name in ROLES:
        parser.add_argument("--" + name + "-bin", type=Path)
    parser.add_argument("--expect-plan-sha256", help="stage only after matching the separately reviewed plan")
    parser.add_argument("--publish", type=Path)
    parser.add_argument("--expect-preview-sha256")
    args = parser.parse_args()
    try:
        require((args.publish is None) == (args.expect_preview_sha256 is None))
        require(args.publish is None or args.expect_plan_sha256 is not None)
        plan, parts = prepare(args)
        bins = [getattr(args, name + "_bin") for name in ROLES]
        if args.expect_plan_sha256 is None:
            require(not any(bins))
            result = plan
        else:
            require(all(bins))
            JOINT["exact_pin"](wire(plan), args.expect_plan_sha256)
            outputs, evidence = stage(args, plan, parts)
            bundle = package(plan, outputs, evidence)
            result = {"schema": "simumonde-detached-carrier-fork-preview-v1",
                      "plan_sha256": args.expect_plan_sha256, "evidence": evidence,
                      "output_sha256": {name: sha(body) for name, body in outputs.items()},
                      "fork_sha256": sha(bundle), "published": False, "world_state_migrated": False}
            if args.publish is not None:
                JOINT["exact_pin"](wire(result), args.expect_preview_sha256)
                RNG["emit"](args.publish, bundle)
                result["published"] = True
    except RNG["PublicationUncertain"]:
        parser.exit(3, "detached output may exist; verify its exact bytes before retrying\n")
    except (OSError, ValueError, KeyError, TypeError, RecursionError, tarfile.TarError,
            subprocess.SubprocessError):
        parser.exit(2, "detached neutral carrier fork refused\n")
    sys.stdout.buffer.write(wire(result))


if __name__ == "__main__":
    main()
