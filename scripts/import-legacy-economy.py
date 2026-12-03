#!/usr/bin/env python3
"""Read only the economic projection of a legacy World.serialize() v3 JSON."""
import argparse
import json
from pathlib import Path
import struct
import subprocess
import sys

MAX_JSON = 16 * 1024 * 1024
MAX_AGENTS = 100_000
MAX_SAFE = 9_007_199_254_740_991
MAGIC = b"SMEV3P01"


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError(f"duplicate JSON key {key[:80]!r}")
        result[key] = value
    return result


def nonstandard_constant(token):
    raise ValueError(f"non-JSON constant {token}")


def obj(value, field):
    if not isinstance(value, dict):
        raise ValueError(f"{field} must be an object")
    return value


def sequence(value, field, limit):
    if not isinstance(value, list) or len(value) > limit:
        raise ValueError(f"{field} must be an array of at most {limit} elements")
    return value


def uint(value, field):
    # Reject bool, exponents and decimal tokens even if numerically integral.
    if type(value) is not int or not 0 <= value <= MAX_SAFE:
        raise ValueError(f"{field} must be a nonnegative safe integer")
    return value


def parse_save(data):
    return obj(
        json.loads(data.decode("utf-8"), object_pairs_hook=unique_object,
                   parse_constant=nonstandard_constant),
        "save",
    )


def projection(doc):
    version = uint(doc["v"], "v")
    count = uint(doc["capacity"], "capacity")
    if version != 3 or not 1 <= count <= MAX_AGENTS:
        raise ValueError("expected legacy save version 3 and supported capacity")
    business = sequence(doc["businessCash"], "businessCash", 4)
    if len(business) != 4:
        raise ValueError("businessCash must contain exactly four balances")
    base = [version, count, uint(doc["treasury"], "treasury")]
    base += [uint(value, "businessCash") for value in business]
    for key in ("food", "foodPrice", "farmStock", "sales", "wagesPaid", "ledgerSeq"):
        base.append(uint(doc[key], key))
    out = bytearray(MAGIC)
    out.extend(struct.pack("<13Q", *base))

    extra = sequence(doc.get("extraMarketAccounts", []), "extraMarketAccounts", 1)
    out.append(len(extra))
    if extra:
        east = obj(extra[0], "extraMarketAccounts[0]")
        if east["id"] != "market-east":
            raise ValueError("unsupported extra market identity")
        out.extend(struct.pack("<3Q", *(uint(east[k], f"market-east.{k}")
                                        for k in ("stock", "cash", "price"))))

    legacy = sequence(doc["legacyWageArrears"], "legacyWageArrears", 3 * count)
    eastern = sequence(doc["eastWageArrears"], "eastWageArrears", count)
    wallets = sequence(obj(doc["arrays"], "arrays")["wallet"], "arrays.wallet", count)
    if len(wallets) != count:
        raise ValueError("arrays.wallet length differs from capacity")
    out.extend(struct.pack("<2I", len(legacy), len(eastern)))
    for field, claims in (("legacyWageArrears", legacy), ("eastWageArrears", eastern)):
        for pair in claims:
            if len(sequence(pair, field, 2)) != 2:
                raise ValueError(f"{field} row must contain exactly a key and an amount")
            out.extend(struct.pack("<2Q", uint(pair[0], field), uint(pair[1], field)))
    for wallet in wallets:
        out.extend(struct.pack("<Q", uint(wallet, "arrays.wallet")))
    return out


def continuation(doc, base):
    count = uint(doc["capacity"], "capacity")
    if len(doc.get("extraMarketAccounts", [])) != 1:
        raise ValueError("East seed requires the explicit East market account")
    saved_time = uint(doc["time"], "time")
    last = uint(doc["lastEconomyAt"], "lastEconomyAt")
    if not 0 <= saved_time - last < 300:
        raise ValueError("East seed requires a time within one economy period")
    cursor = uint(doc["eastWageCursor"], "eastWageCursor")
    if cursor >= count:
        raise ValueError("eastWageCursor outside population")

    for key in ("centralSuspended", "eastSuspended"):
        if type(doc[key]) is not bool or doc[key]:
            raise ValueError(f"{key} must be false for the open-market seed")
    closing = set()
    for key in ("liquidatingFirms", "dissolvedFirms"):
        firms = sequence(doc[key], key, 4)
        seen = set()
        for raw in firms:
            firm = uint(raw, key)
            if firm not in (1, 2, 3, 5) or firm in seen:
                raise ValueError("invalid or duplicate lifecycle firm")
            seen.add(firm)
            closing.add(firm)
    if {3, 5} & closing:
        raise ValueError("East seed does not support liquidating or dissolved markets")
    overrides = set()
    for pair in sequence(doc["capacityOverrides"], "capacityOverrides", 6):
        if len(sequence(pair, "capacityOverrides row", 2)) != 2:
            raise ValueError("invalid capacity override row")
        place, limit = pair
        if not isinstance(place, str) or not place or place in overrides:
            raise ValueError("invalid or duplicate capacity override")
        overrides.add(place)
        if uint(limit, "capacity override") == 0 and place in ("market", "market-east"):
            raise ValueError("East seed requires both markets open")

    arrays = obj(doc["arrays"], "arrays")
    columns = []
    for field in ("jobs", "employer", "activity", "workSeconds"):
        column = sequence(arrays[field], f"arrays.{field}", count)
        if len(column) != count:
            raise ValueError(f"arrays.{field} length differs from capacity")
        columns.append(column)

    east_remainders = {}
    seen = set()
    for pair in sequence(doc["wageRemainders"], "wageRemainders", 4 * count):
        if len(sequence(pair, "wageRemainders row", 2)) != 2:
            raise ValueError("invalid wageRemainders row")
        key = uint(pair[0], "wageRemainders key")
        value = pair[1]
        firm, slot = divmod(key, count)
        if (firm not in (1, 2, 3, 5) or key in seen or
                type(value) not in (int, float) or not 0 < value < 400):
            raise ValueError("invalid or duplicate wage remainder")
        seen.add(key)
        if firm == 5:
            east_remainders[slot] = value

    out = bytearray(b"SMEV3C01")
    out.extend(struct.pack("<I", len(base)))
    out.extend(base)
    out.extend(struct.pack("<3Q", last, saved_time, cursor))
    for slot, (job, employer, activity, seconds) in enumerate(zip(*columns)):
        job = uint(job, "arrays.jobs")
        employer = uint(employer, "arrays.employer")
        activity = uint(activity, "arrays.activity")
        if job > 4 or employer > 5 or activity > 6:
            raise ValueError("invalid job, employer or activity code")
        if type(seconds) not in (int, float) or not 0 <= seconds <= 87_600:
            raise ValueError("invalid workSeconds")
        if struct.unpack("<f", struct.pack("<f", seconds))[0] != seconds:
            raise ValueError("workSeconds is not an exact legacy Float32 value")
        out.extend(struct.pack("<BBBfd", job, employer, activity, seconds,
                               east_remainders.get(slot, 0)))
    return out



def main():
    parser = argparse.ArgumentParser(
        description="Read a v3 JSON save and print its validated Rust economy projection; "
                    "not a World migration. The input is never modified.",
        epilog="Build the engine with: cargo build --locked -p simumonde-agents "
               "--features economy --bin simumonde-legacy-economy-import",
    )
    parser.add_argument("save", type=Path, help="legacy JSON (≤16 MiB), or native input for --advance-east")
    parser.add_argument("--engine", type=Path, required=True, help="path to the compiled Rust importer")
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--seed-east", type=Path, metavar="NEW", help="create a fresh East native checkpoint")
    modes.add_argument("--advance-east", type=Path, metavar="NEW", help="advance an East checkpoint into a new file")
    parser.add_argument("--at", type=int, help="integral simulated seconds")
    parser.add_argument("--route", choices=("connected", "blocked"), help="explicit future supplier policy")
    parser.add_argument("--east", choices=("open", "closed"), help="explicit future East availability")
    parser.add_argument("--central", choices=("open", "closed"), help="explicit future Central availability")
    parser.add_argument("--close-slot", type=int, action="append", default=[], help="selected East work slot for a closed period")
    options = parser.parse_args()
    advance_options = (options.at, options.route, options.east, options.central)
    if options.advance_east:
        if any(value is None for value in advance_options) or not 0 <= options.at <= MAX_SAFE:
            parser.error("--advance-east needs --at, --route, --east and --central")
        if options.close_slot and (options.east != "closed" or
                                   any(not 0 <= n < MAX_AGENTS for n in options.close_slot)):
            parser.error("--close-slot needs a closed East and bounded population slots")
    elif any(value is not None for value in advance_options) or options.close_slot:
        parser.error("future policy options require --advance-east")
    try:
        engine = str(options.engine.resolve())
        if options.advance_east:
            return subprocess.run(
                [engine, "advance-east", str(options.save), str(options.advance_east),
                 str(options.at), options.route, options.east, options.central,
                 *map(str, options.close_slot)], check=False,
            ).returncode
        with options.save.open("rb") as source:
            data = source.read(MAX_JSON + 1)
        if len(data) > MAX_JSON:
            raise ValueError("legacy JSON exceeds 16 MiB")
        document = parse_save(data)
        frame = projection(document)
        if options.seed_east:
            return subprocess.run([engine, "seed-east", str(options.seed_east)],
                                  input=continuation(document, frame), check=False).returncode
        return subprocess.run([engine], input=frame, check=False).returncode
    except (OSError, ValueError, KeyError, RecursionError) as error:
        print(f"legacy economy import: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
