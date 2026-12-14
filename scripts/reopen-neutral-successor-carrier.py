#!/usr/bin/env python3
"""Read back all three independently pinned native checkpoints from a transferred carrier."""
import argparse
from contextlib import ExitStack
import json
from pathlib import Path
import runpy
import subprocess
import sys
import tarfile
import tempfile

RECEIVE = runpy.run_path(str(Path(__file__).with_name("receive-neutral-rng-successor.py")))
JOINT, TWO, RNG = (RECEIVE[name] for name in ("JOINT", "TWO", "RNG"))
require, wire = (RECEIVE[name] for name in ("require", "wire"))
checked = TWO["checked"]
ROLES = ("navigation", "admission", "scenario")


def readback(args):
    pins = {role: getattr(args, role + "_sha256") for role in ROLES}
    require(len(set(pins.values())) == 3)
    raw = JOINT["read"](args.carrier, RECEIVE["MAX_CARRIER"])
    JOINT["exact_pin"](raw, args.carrier_sha256)
    parts, lineage, manifest = RECEIVE["decode_member_set"](raw, args.successor_sha256)
    profile, _, places = TWO["TOOLS"]["PROFILES"][lineage["regional_layout"]]
    geometry = profile.split("-")[1]

    with tempfile.TemporaryDirectory(prefix="simumonde-carrier-readback-") as directory, ExitStack() as stack:
        root = Path(directory)
        native = {
            role: stack.enter_context(RNG["NATIVE"]["verified_linux_runner"](
                getattr(args, role + "_bin"), pins[role]))
            for role in ROLES
        }
        paths = {kind: root / RECEIVE["SET_FILES"][kind] for kind in parts}
        for kind, path in paths.items():
            path.write_bytes(parts[kind])

        nav_path = paths["navigation"]
        status = checked(native["navigation"]("status", nav_path))
        count, _, nav_tick = TWO["nav_status"](status, geometry)

        adm_path = paths["admission"]
        catalogue = json.loads(checked(native["admission"]("bundle-catalogue-json", adm_path)))
        rev, tick = catalogue["revision"], catalogue["ticks"]
        require(catalogue["schema"] == "simumonde-neutral-clocked-place-catalogue-json-v1"
                and type(rev) is int and rev >= 0 and type(tick) is int and tick >= 0
                and [row["id"] for row in catalogue["places"]] == sorted((*places, "park")))
        clock = root / "temporary-admission-clock"
        restored = native["admission"]("bundle-restore-clock", adm_path, clock)
        require(not restored.returncode and not restored.stderr and not restored.stdout)
        rows = checked(native["admission"]("clock-status", clock)).decode("ascii").splitlines()
        require(len(rows) > 2 and rows[0] == "scope\tneutral-clocked-admission-map")
        fields = rows[1].split("\t")
        require(len(fields) == 5 and fields[:3] == ["clock", str(rev), str(tick)]
                and fields[3].isascii() and fields[3].isdecimal())
        debt = int(fields[3])

        scenario = paths["rng-scenario"]
        state = json.loads(checked(native["scenario"]("status", scenario)))
        generation = lineage["generation"]
        require(type(state["tick"]) is int and state["tick"] == generation
                and type(state["rng_state"]) is int and 0 <= state["rng_state"] <= 0xFFFFFFFF
                and state["tick_ms"] == RNG["STEP_MS"] and state["plan_length"] == 1
                and state["debt_ms"] == state["dropped_ms"] == 0)
        receipt = json.loads(checked(native["scenario"](
            "verify-advance-receipt", scenario, f"neutral-rng-joint-step-{generation:02}",
            str(RNG["STEP_MS"]))))
        require(receipt == {"schema": "simumonde-scenario-advance-receipt-v1", "matched": True})
        require(all(JOINT["read"](path, len(parts[kind])) == parts[kind]
                    for kind, path in paths.items()))

    return {"schema": "simumonde-native-carrier-readback-v1",
            "carrier_sha256": args.carrier_sha256, "lineage": lineage, "operators": pins,
            "members": manifest, "navigation": {"population": count, "tick": nav_tick},
            "admission": {"revision": rev, "tick": tick, "debt_ms": debt},
            "rng_scenario": {"tick": generation, "rng_state": state["rng_state"],
                             "advance_receipt_verified": True},
            "replayed": False, "published": False, "world_state_migrated": False}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("carrier", type=Path)
    for name in ("carrier", "successor", *ROLES):
        parser.add_argument("--" + name + "-sha256", required=True)
    for name in ROLES:
        parser.add_argument("--" + name + "-bin", required=True, type=Path)
    try:
        result = readback(parser.parse_args())
    except (OSError, ValueError, KeyError, TypeError, RecursionError, tarfile.TarError,
            subprocess.SubprocessError):
        parser.exit(2, "native neutral carrier readback refused\n")
    sys.stdout.buffer.write(wire(result))


if __name__ == "__main__":
    main()
