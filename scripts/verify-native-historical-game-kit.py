#!/usr/bin/env python3
"""Prove the standalone kit from two independent source generations."""
import argparse
import hashlib
import json
from pathlib import Path
import runpy
import subprocess
import tarfile
import tempfile

HERE = Path(__file__).resolve().parent
TOOLS = runpy.run_path(str(HERE / "package-native-historical-game-kit.py"))
NAME = TOOLS["NAME"]


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def verify(native, binary_sha256, generator, root):
    archives = []
    for label in ("first candidate", "second candidate"):
        d = root / label
        d.mkdir()
        subprocess.run(
            [generator, d / "source.bin", d / "reference.bin"], check=True,
            cwd=d, capture_output=True, timeout=8,
        )
        archives.append(TOOLS["package"](native, binary_sha256, d, d))
    first, second = archives
    digest = sha(first)
    for archive in archives:
        require(sha(archive) == digest and archive.with_suffix(".tar.sha256").read_text(
            encoding="ascii") == f"{digest}  {archive.name}\n", "nonreproducible kit or checksum")
    extracted = root / "extracted kit"
    expected = {f"bin/{NAME}", "QUICKSTART.md", "samples/layout.txt", "samples/decisions.txt",
                "samples/source.bin", "samples/reference.bin"}
    with tarfile.open(first, "r:") as stream:
        members = stream.getmembers()
        require(len(members) == len(expected) + 1 and
                {item.name for item in members} == expected | {"SHA256SUMS"} and
                all(item.isfile() for item in members), "unexpected archive entries")
        stream.extractall(extracted, filter="data")
    sums = {}
    for line in (extracted / "SHA256SUMS").read_text(encoding="ascii").splitlines():
        checksum, name = line.split("  ", 1)
        require(name not in sums, "duplicate member checksum")
        sums[name] = checksum
    require(sums.keys() == expected and all(sha(extracted / k) == v for k, v in sums.items())
            and sums[f"bin/{NAME}"] == binary_sha256, "extracted member digest mismatch")

    cli = extracted / "bin" / NAME
    layout = (extracted / "samples/layout.txt").read_bytes()
    source = extracted / "samples/source.bin"
    plan = extracted / "planned.bin"
    result = extracted / "completed.bin"

    def run(*args, expected_success=True):
        outcome = subprocess.run([cli, *args], input=layout, cwd=extracted,
                                 capture_output=True, timeout=8)
        if expected_success:
            require(outcome.returncode == 0 and not outcome.stderr, "extracted command failed")
            return json.loads(outcome.stdout)
        require(outcome.returncode != 0 and not outcome.stdout, "unclean refusal")

    author = ("--plan", source, plan, "samples/decisions.txt")
    require(run(*author) == {"scope": "one-historical-game-plan", "agents": 2},
            "wrong sender receipt")
    plan_digest = sha(plan)
    step = run(plan, result)
    require(step["scope"] == "one-historical-game-step" and step["tick"] == 2
            and result.read_bytes() == (extracted / "samples/reference.bin").read_bytes(),
            "fresh receiver differs from uninterrupted reference")
    run(*author, expected_success=False)
    run(plan, result, expected_success=False)
    require(sha(plan) == plan_digest and sha(source) == sums["samples/source.bin"]
            and sha(result) == sums["samples/reference.bin"], "refusal changed artifacts")
    return {"scope": "self-authored-offline-gameplay-kit", "archive_sha256": digest,
            "binary_sha256": binary_sha256, "native_reference_match": True,
            "separate_processes": True, "no_clobber": True, "tick": step["tick"]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--native", required=True, type=Path)
    parser.add_argument("--binary-sha256", required=True)
    parser.add_argument("--generator", required=True, type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="simumonde-historical-game-kit-") as directory:
        print(json.dumps(verify(args.native.resolve(), args.binary_sha256,
                                args.generator.resolve(), Path(directory)), sort_keys=True))


if __name__ == "__main__":
    main()
