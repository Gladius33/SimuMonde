#!/usr/bin/env python3
"""Replay a bounded neutral successor and release one independently usable member."""
import argparse
import io
import json
import os
from pathlib import Path
import runpy
import subprocess
import sys
import tarfile
import tempfile

HERE = Path(__file__).resolve().parent
JOINT = runpy.run_path(str(HERE / "continue-neutral-rng-cut.py"))
RNG, TWO = JOINT["RNG"], JOINT["TWO"]
sha, wire, require = (JOINT[k] for k in ("sha", "wire", "require"))
KINDS = (*TWO["KINDS"], "rng-scenario")



SET_FILES = {kind: kind + ".bin" for kind in KINDS}
MAX_CARRIER = 3 * RNG["TOOLS"]["MAX_PART"] + 32 * 1024


def member_set_archive(parts, lineage):
    # Fixed paths, sorted members, normalized metadata and no executable files.
    # This is a carrier for three checkpoint bytes, not a joined World.
    require(set(parts) == set(KINDS))
    data = {}
    manifest = {}
    for kind in sorted(KINDS):
        part = parts[kind]
        require(type(part) is bytes and 0 < len(part) <= RNG["TOOLS"]["MAX_PART"])
        filename = SET_FILES[kind]
        manifest[kind] = {"filename": filename, "bytes": len(part), "sha256": sha(part)}
        data[filename] = part
    data["RECEIPT.json"] = wire({"schema": "simumonde-neutral-successor-member-set-v1",
                                 "lineage": lineage, "members": manifest,
                                 "shared_live_state": False, "world_state_migrated": False})
    buffer = io.BytesIO()
    with tarfile.open(fileobj=buffer, mode="w", format=tarfile.USTAR_FORMAT) as archive:
        for filename, raw in sorted(data.items()):
            entry = tarfile.TarInfo(filename)
            entry.size = len(raw)
            entry.mode = 0o600
            archive.addfile(entry, io.BytesIO(raw))
    raw = buffer.getvalue()
    require(len(raw) <= MAX_CARRIER)
    return raw, manifest



def decode_member_set(raw, expected_successor):
    # No extraction of archive-controlled paths. The original bytes must equal
    # a reconstruction using the four fixed paths and canonical metadata.
    require(0 < len(raw) <= MAX_CARRIER)
    names = {path: kind for kind, path in SET_FILES.items()}
    parts, receipt = {}, None
    with tarfile.open(fileobj=io.BytesIO(raw), mode="r:") as archive:
        for index, entry in enumerate(archive):
            require(index <= len(KINDS) and entry.isfile() and entry.mode == 0o600)
            if entry.name == "RECEIPT.json":
                require(receipt is None and 0 < entry.size <= 4096)
                with archive.extractfile(entry) as stream:
                    receipt = json.loads(stream.read())
            else:
                require(entry.name in names and 0 < entry.size <= RNG["TOOLS"]["MAX_PART"])
                kind = names[entry.name]
                require(kind not in parts)
                with archive.extractfile(entry) as stream:
                    parts[kind] = stream.read()
                require(len(parts[kind]) == entry.size)
    require(type(receipt) is dict and type(receipt.get("lineage")) is dict)
    lineage = receipt["lineage"]
    require(set(lineage) == {
        "generation", "root_overlay_sha256", "overlay_review_sha256", "successor_sha256",
        "regional_layout", "equal_elapsed_input_ms",
    })
    require(type(lineage["generation"]) is int and 1 <= lineage["generation"] <= JOINT["MAX_GENERATION"])
    for key in ("root_overlay_sha256", "overlay_review_sha256", "successor_sha256"):
        require(RNG["SOURCE"]["digest"](lineage[key]))
    require(lineage["successor_sha256"] == expected_successor
            and lineage["regional_layout"] in TWO["TOOLS"]["PROFILES"]
            and (lineage["equal_elapsed_input_ms"] is None
                 or (type(lineage["equal_elapsed_input_ms"]) is int
                     and lineage["equal_elapsed_input_ms"] == RNG["STEP_MS"])))
    canonical, manifest = member_set_archive(parts, lineage)
    require(canonical == raw)
    return parts, lineage, manifest


def reconstruct(args, review, root_plan, root_bodies, initial, count):
    """Derive exact bytes from the root, never by promoting a recorded receipt."""
    require(type(count) is int and 1 <= count <= JOINT["MAX_GENERATION"])
    bodies, pair_plan, prior = root_bodies, root_plan, None
    parent = args.overlay_sha256
    rng_pin = sha(initial)
    with tempfile.TemporaryDirectory(prefix="simumonde-only-replay-") as folder, \
         RNG["NATIVE"]["verified_linux_runner"](args.scenario_bin, review["scenario_sha256"]) as run:
        scenario = Path(folder) / "scenario"
        scenario.write_bytes(initial)
        RNG["verify_rng"](run, scenario, review, initial)
        for generation in range(1, count + 1):
            plan = JOINT["operation"](args, parent, pair_plan, rng_pin, review)
            require(plan["generation"] == generation)
            state = JOINT["step_rng"](run, scenario, generation)
            rng = JOINT["read"](scenario, RNG["TOOLS"]["MAX_PART"])
            pair, bodies, prior = JOINT["advance_pair"](args, review, pair_plan, bodies, prior)
            last = JOINT["encode"](plan, pair, rng, state)
            require(len(last) <= JOINT["MAX"])
            parent, rng_pin = sha(last), sha(rng)
            pair_plan = TWO["next_plan"](sha(pair), review["cut_review_sha256"], generation, bodies,
                                         root_plan["operators"], getattr(args, "same_elapsed", False),
                                         root_plan.get("regional_layout", TWO["TOOLS"]["LAYOUT"]))
    return last



def carrier_main(options):
    parser = argparse.ArgumentParser(description="Inspect one exact neutral checkpoint carrier offline.")
    parser.add_argument("archive", type=Path)
    parser.add_argument("--archive-sha256", required=True)
    parser.add_argument("--expected-successor-sha256", required=True)
    parser.add_argument("--component", choices=KINDS)
    parser.add_argument("--destination", type=Path)
    args = parser.parse_args(options)
    try:
        require(args.destination is None or args.component is not None)
        raw = JOINT["read"](args.archive, MAX_CARRIER)
        JOINT["exact_pin"](raw, args.archive_sha256)
        parts, lineage, manifest = decode_member_set(raw, args.expected_successor_sha256)
        if args.destination is not None:
            RNG["emit"](args.destination, parts[args.component])
        result = {"schema": "simumonde-verified-neutral-carrier-v1",
                  "archive_sha256": args.archive_sha256, "lineage": lineage,
                  "members": manifest, "selected": args.component,
                  "extracted": args.destination is not None,
                  "genesis_replayed_locally": False, "world_state_migrated": False}
    except (OSError, ValueError, KeyError, TypeError, RecursionError, tarfile.TarError):
        parser.exit(2, "neutral successor carrier refused\n")
    sys.stdout.buffer.write(wire(result))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("overlay", type=Path)
    parser.add_argument("parent", type=Path)
    parser.add_argument("--same-elapsed", action="store_true")
    parser.add_argument("--paused-genesis", action="store_true",
                        help="Replay from a paused original, resuming navigation only at generation one")
    parser.add_argument("--component", choices=(*KINDS, "all"), required=True)
    for name in ("overlay-sha256", "review-sha256", "parent-sha256", "navigation-sha256", "admission-sha256"):
        parser.add_argument("--" + name, required=True)
    parser.add_argument("--destination", type=Path)
    parser.add_argument("--expect-inspection-sha256")
    for name in ("navigation", "admission", "scenario"):
        parser.add_argument("--" + name + "-bin", type=Path)
    args = parser.parse_args()
    try:
        bins = [getattr(args, name + "_bin") for name in ("navigation", "admission", "scenario")]
        if args.destination is None:
            require(args.expect_inspection_sha256 is None and not any(bins))
        else:
            require(all(bins) and not os.path.lexists(args.destination))
        review, root_plan, root_bodies, initial = JOINT["root_state"](args)
        plan, _, _, bodies, _, scenario, _, captured = JOINT["last_cut"](args, review, root_plan, initial)
        parts = bodies | {"rng-scenario": scenario}
        lineage = {"generation": plan["generation"], "root_overlay_sha256": args.overlay_sha256,
                   "overlay_review_sha256": args.review_sha256, "successor_sha256": args.parent_sha256}
        if args.component == "all":
            lineage.update(regional_layout=plan.get("regional_layout", TWO["TOOLS"]["LAYOUT"]),
                           equal_elapsed_input_ms=plan.get("equal_elapsed_input_ms"))
            chosen, manifest = member_set_archive(parts, lineage)
            result = {"schema": "simumonde-reviewed-neutral-successor-member-set-v1",
                      "component": "all", "members": manifest, "archive_sha256": sha(chosen)}
        else:
            chosen = parts[args.component]
            result = {"schema": "simumonde-reviewed-neutral-successor-member-v1",
                      "component": args.component, "component_sha256": sha(chosen)}
        # For this opt-in lineage, the reviewed inspection binds the replay policy
        # as well as the bytes. Keep the existing inspection format otherwise.
        if args.paused_genesis:
            result["paused_navigation_genesis"] = True
        result.update(lineage, bytes=len(chosen), verified_against_genesis=False,
                      extracted=False, world_state_migrated=False)
        if args.destination is not None:
            JOINT["exact_pin"](wire(result), args.expect_inspection_sha256)
            require(reconstruct(args, review, root_plan, root_bodies, initial, plan["generation"]) == captured)
            RNG["emit"](args.destination, chosen)
            result.update(verified_against_genesis=True, extracted=True)
    except (OSError, ValueError, KeyError, TypeError, RecursionError, subprocess.SubprocessError):
        parser.exit(2, "neutral successor member refused\n")
    sys.stdout.buffer.write(wire(result))


if __name__ == "__main__":
    if sys.argv[1:2] == ["--inspect-carrier"]:
        carrier_main(sys.argv[2:])
    else:
        main()
