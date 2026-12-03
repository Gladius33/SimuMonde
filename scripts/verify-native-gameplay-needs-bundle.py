#!/usr/bin/env python3
"""Verify the standalone gameplay archive and run only its extracted executable."""
import argparse
from filecmp import cmp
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


def digest(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def verify(args, root):
    tools = runpy.run_path(str(HERE / "package-native-gameplay-needs.py"))
    package = tools["package"]
    binary_name = tools["NAME"]
    archive = package(args.bin_dir, root / "one", args.target)
    duplicate = package(args.bin_dir, root / "two", args.target)
    sidecar = archive.with_suffix(".tar.sha256")
    sha = digest(archive)
    expected_checksum = f"{sha}  {archive.name}\n".encode("ascii")
    require(sidecar.read_bytes() == expected_checksum == duplicate.with_suffix(".tar.sha256").read_bytes()
            and cmp(archive, duplicate, shallow=False), "bundle or checksum was not reproducible")
    try:
        package(args.bin_dir, archive.parent, args.target)
    except FileExistsError:
        pass
    else:
        raise ValueError("packager replaced an existing archive")
    require(digest(archive) == sha and sidecar.read_bytes() == expected_checksum,
            "refused archive replacement did not preserve bytes")

    extracted = root / "extracted"
    expected = {"QUICKSTART.md", "samples/archived.steps", f"bin/{binary_name}"}
    with tarfile.open(archive, "r:") as stream:
        entries = stream.getmembers()
        require(len(entries) == len(expected) + 1 and
                {member.name for member in entries} == expected | {"SHA256SUMS"}
                and all(member.isfile() for member in entries), "archive has unexpected members")
        stream.extractall(extracted, filter="data")
    sums = {}
    for line in (extracted / "SHA256SUMS").read_text(encoding="ascii").splitlines():
        checksum, name = line.split("  ", 1)
        require(name not in sums, "duplicate member checksum")
        sums[name] = checksum
    require(sums.keys() == expected and all(digest(extracted / name) == sums[name] for name in expected),
            "extracted member checksum mismatch")

    cli = extracted / "bin" / binary_name
    split = root / "split native gameplay"
    batch = root / "batch native gameplay"
    wrong = root / "wrong native format"
    corrupt = root / "corrupt gameplay"
    sample = extracted / "samples/archived.steps"

    def run(*values, command_input=None):
        return json.loads(subprocess.check_output(
            [cli, *values], cwd=extracted, input=command_input, timeout=8,
        ))

    def reject(*values, command_input=None):
        result = subprocess.run(
            [cli, *values], cwd=extracted, input=command_input, capture_output=True, timeout=8,
        )
        require(result.returncode != 0 and not result.stdout,
                "invalid operation did not fail cleanly")

    require(run("init", split, "28800", "4", "74") == run("init", batch, "28800", "4", "74"),
            "independent gameplay checkpoint initialization differs")
    inputs = [line.split() for line in sample.read_text(encoding="ascii").splitlines()
              if line and not line.startswith("#")]
    archive_rows = [
        line.split("\t") for line in (HERE.parent / "fixtures/needs-v0.4.126.tsv")
        .read_text(encoding="ascii").splitlines()
    ]
    require(len(inputs) == len(archive_rows) == 13, "wrong sample input size")
    events = []
    for (time, mode), row in zip(inputs, archive_rows, strict=True):
        expected_mode = "rest-at-destination" if row[1:3] == ["3", "1"] else "other"
        require(time == row[0] and mode == expected_mode, "sample does not match public reference input")
        event = run("step", split, time, mode)
        state = event["state"]
        require(
            state == {"scope": "historical-gameplay-only", "sim_seconds": float(row[0]),
                      "hunger": int(row[4]), "energy": int(row[5]),
                      "hunger_remainder_bits": int(row[7]), "energy_remainder_bits": int(row[8])}
            and event["elapsed"] == float(row[3])
            and event["hunger_delta"] == int(row[10]) and event["energy_delta"] == int(row[11]),
            "extracted step differs from archived gameplay observation",
        )
        events.append(event)
    final = events[-1]["state"]
    require(run("run", batch, command_input=sample.read_bytes()) == {"state": final, "events": events}
            and run("status", split) == final and cmp(split, batch, shallow=False),
            "batch and separately restarted steps did not produce identical state")

    saved = split.read_bytes()
    reject("init", split, "29000", "0", "0")
    reject("run", split, command_input=b"140001 other\n139000 other\n")
    require(split.read_bytes() == saved, "existing or invalid step changed completed checkpoint")
    wrong.write_bytes(b"not the gameplay format")
    damaged = bytearray(saved)
    damaged[16] ^= 1
    corrupt.write_bytes(damaged)
    for path in wrong, corrupt:
        before = path.read_bytes()
        reject("status", path)
        reject("step", path, "140001", "other")
        reject("init", path, "28800", "4", "74")
        require(path.read_bytes() == before, "invalid checkpoint was overwritten")
    return {"archive": archive.name, "sha256": sha, "observations": len(events),
            "final": final}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", required=True, type=Path)
    parser.add_argument("--target", required=True)
    args = parser.parse_args()
    try:
        with tempfile.TemporaryDirectory(prefix="simumonde-gameplay-needs-bundle-") as directory:
            result = verify(args, Path(directory))
    except (OSError, ValueError, KeyError, tarfile.TarError, subprocess.SubprocessError) as error:
        parser.exit(1, f"gameplay bundle verification failed: {error}\n")
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
