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


def projection(data):
    doc = obj(
        json.loads(data.decode("utf-8"), object_pairs_hook=unique_object,
                   parse_constant=nonstandard_constant),
        "save",
    )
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


def main():
    parser = argparse.ArgumentParser(
        description="Read a v3 JSON save and print its validated Rust economy projection; "
                    "not a World migration. The input is never modified.",
        epilog="Build the engine with: cargo build --locked -p simumonde-agents "
               "--features economy --bin simumonde-legacy-economy-import",
    )
    parser.add_argument("save", type=Path, help="legacy UTF-8 JSON file (maximum 16 MiB)")
    parser.add_argument("--engine", type=Path, required=True, help="path to the compiled Rust importer")
    options = parser.parse_args()
    try:
        with options.save.open("rb") as source:
            data = source.read(MAX_JSON + 1)
        if len(data) > MAX_JSON:
            raise ValueError("legacy JSON exceeds 16 MiB")
        frame = projection(data)
        return subprocess.run([str(options.engine.resolve())], input=frame, check=False).returncode
    except (OSError, ValueError, KeyError, RecursionError) as error:
        print(f"legacy economy import: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
