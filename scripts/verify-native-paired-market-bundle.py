#!/usr/bin/env python3
"""Run the trusted freshly packaged offline scenario after strict inspection."""

import argparse
import csv
import hashlib
import json
from pathlib import Path
import runpy
import subprocess
import tarfile
import tempfile

HERE = Path(__file__).resolve().parent


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def rows(data, key):
    records = list(csv.DictReader(data.splitlines(), delimiter="\t"))
    result = {row[key]: row for row in records}
    require(len(result) == len(records), "duplicate scenario row")
    return result


def verify(args, root):
    tools = runpy.run_path(str(HERE / "package-native-paired-market.py"))
    package = tools["package"]
    binary_name, sample = tools["NAME"], tools["REFERENCE"]
    archive = package(args.bin_dir, root / "one", args.target)
    duplicate = package(args.bin_dir, root / "two", args.target)
    inspect = runpy.run_path(str(HERE / "export-native-headless.py"))["inspect"]
    checked = inspect(archive, "paired")
    second = inspect(duplicate, "paired")
    require(checked["sha256"] == second["sha256"]
            and archive.read_bytes() == duplicate.read_bytes(),
            "paired archive bytes were not reproducible")
    try:
        package(args.bin_dir, archive.parent, args.target)
    except FileExistsError:
        pass
    else:
        raise ValueError("packager replaced an existing archive")
    require(inspect(archive, "paired") == checked, "refused archive replacement modified output")

    extracted = root / "extracted"
    extracted.mkdir()
    with tarfile.open(archive, "r:") as stream:
        for record in checked["members"]:
            name = record["name"]  # Strictly allowlisted by the shared inspector.
            entry = stream.getmember(name)
            with stream.extractfile(entry) as source:
                data = source.read(record["bytes"] + 1)
            require(len(data) == record["bytes"]
                    and hashlib.sha256(data).hexdigest() == record["sha256"],
                    "inspected member bytes changed")
            path = extracted / name
            path.parent.mkdir(exist_ok=True)
            with path.open("xb") as target:
                target.write(data)
            path.chmod(0o755 if name == f"bin/{binary_name}" else 0o644)

    executable = extracted / "bin" / binary_name

    def run(*argv):
        return subprocess.check_output([executable, *argv], cwd=extracted, text=True, timeout=8)

    def rejected(*argv):
        result = subprocess.run([executable, *argv], cwd=extracted, capture_output=True, timeout=8)
        return result.returncode != 0 and not result.stdout

    require("simumonde-paired-market demo <file>" in run("--help"), "not the actual paired demo binary")
    reference = rows((extracted / "samples" / sample).read_text(encoding="ascii"), "observation")
    split = extracted / "split.state"
    contiguous = extracted / "contiguous.state"
    resumed = rows(run("demo", split), "stage")
    direct = rows(run("demo", contiguous, "--uninterrupted"), "stage")
    require([*resumed] == ["queued", "closed-handoff", "resumed", "open-sales", "payroll-freight"],
            "unexpected paired market steps")
    require({k: v for k, v in resumed.items() if k != "resumed"} == direct,
            "reopened native trajectory differs from uninterrupted execution")
    checkpoints = split.read_bytes()
    require(contiguous.read_bytes() == checkpoints,
            "split and uninterrupted scenarios end in different durable states")
    require(
        {k: v for k, v in resumed["closed-handoff"].items() if k != "stage"}
        == {k: v for k, v in resumed["resumed"].items() if k != "stage"},
        "restored closure did not preserve the already posted East sale and queue",
    )
    stages = {"queued": "queued", "closed": "closed-handoff", "reopened": "open-sales"}
    require(reference.keys() == stages.keys(), "unexpected paired historical observation rows")
    for stage, historic in reference.items():
        native = resumed[stages[stage]]
        for field in ("central_open", "freight_connected", "central_cash", "central_stock",
                      "east_cash", "east_stock"):
            require(native[field] == historic[field], f"{stage}: {field} differs from archived observation")
        require(int(native["wallet_total"]) == sum(int(historic[f"wallet{i}"]) for i in range(4))
                and int(native["waiting"]) == len(historic["wait_slots"].split(",")),
                f"{stage}: wallets or waiting differ from archived observation")
    for record in resumed.values():
        require(sum(int(record[key]) for key in ["central_cash", "east_cash", "farm_cash", "wallet_total"]) == 80,
                "paired market failed monetary conservation")
    final = resumed["payroll-freight"]
    require({
        key: final[key] for key in ("farm_cash", "farm_stock", "east_stock", "booked_debt",
                                    "central_sales", "east_sales", "period")
    } == {
        "farm_cash": "3", "farm_stock": "5", "east_stock": "5", "booked_debt": "0",
        "central_sales": "1", "east_sales": "2", "period": "29100",
    }, "posted payroll or procurement differs from the native economic scenario")
    loaded = rows(run("inspect", split), "stage")
    require(loaded == {"inspect": final | {"stage": "inspect"}} and split.read_bytes() == checkpoints,
            "separate read-only inspector did not see the exact final state")
    require(rejected("demo", split) and split.read_bytes() == checkpoints,
            "existing paired checkpoint was not preserved")
    damaged = extracted / "damaged.state"
    damage = checkpoints[:-1] + bytes([checkpoints[-1] ^ 1])
    damaged.write_bytes(damage)
    require(rejected("inspect", damaged) and damaged.read_bytes() == damage,
            "malformed paired checkpoint was accepted or modified")
    return {
        "archive": archive.name, "sha256": checked["sha256"], "observations": len(reference),
        "money": 80, "final_period": int(final["period"]), "restart_matches": True,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", required=True, type=Path)
    parser.add_argument("--target", required=True)
    args = parser.parse_args()
    try:
        with tempfile.TemporaryDirectory(prefix="simumonde-paired-market-bundle-") as directory:
            result = verify(args, Path(directory))
    except (OSError, ValueError, KeyError, tarfile.TarError, subprocess.SubprocessError) as error:
        parser.exit(1, f"paired-market bundle verification failed: {error}\n")
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
