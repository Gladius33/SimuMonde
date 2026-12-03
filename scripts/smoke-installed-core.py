#!/usr/bin/env python3
"""Run the neutral self-test with an independently verified installed scenario executable."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import stat
import subprocess
import tempfile

BINARY = "simumonde-scenario" + (".exe" if os.name == "nt" else "")
MAX_EXECUTABLE = 32 * 1024 * 1024


def require(condition, message):
    if not condition:
        raise ValueError(message)


def verify_binary(path, pin):
    require(path.name == BINARY and re.fullmatch(r"[a-f0-9]{64}", pin),
            f"provide the installed {BINARY} and its trusted lowercase SHA-256")
    info = path.lstat()
    require(stat.S_ISREG(info.st_mode) and 0 < info.st_size <= MAX_EXECUTABLE,
            "installed executable must be a bounded regular file, not a link")
    with path.open("rb") as stream:
        require(os.fstat(stream.fileno()) == info, "installed executable identity changed")
        contents = stream.read(info.st_size + 1)
    require(len(contents) == info.st_size and hashlib.sha256(contents).hexdigest() == pin,
            "installed executable SHA-256 mismatch")
    return path.resolve(strict=True)


def smoke(path, pin):
    binary = verify_binary(path, pin)
    with tempfile.TemporaryDirectory(prefix="simumonde-installed-smoke-") as temp:
        sandbox = Path(temp)
        def run(*args):
            result = subprocess.run([binary, *args], cwd=sandbox, stdin=subprocess.DEVNULL,
                                    capture_output=True, timeout=10, check=False)
            require(result.returncode == 0,
                    f"installed scenario command {args[0]} failed (exit {result.returncode}): "
                    + result.stderr[:240].decode("utf-8", errors="replace").strip())
            return json.loads(result.stdout)

        plan, source, branch = "self-test.plan", "original.bin", "fork.bin"
        (sandbox / plan).write_bytes(b"add 0 2\n")
        original, fork = sandbox / source, sandbox / branch
        seeded = run("init", source, "50", "1", plan)
        require(seeded["tick"] == 0 and seeded["registers"] == ["0", "0", "0", "0"],
                "unexpected initial scenario")
        (sandbox / plan).unlink()  # a resumed checkpoint must not need its source plan
        key = "installed-smoke-first"
        first = run("advance", source, key, "125")
        require(first["outcome"] == "applied" and first["result"]["state"]["tick"] == 2
                and first["result"]["state"]["debt_ms"] == 25, "wrong initial timing")
        second = run("advance", source, "installed-smoke-second", "75")
        state = second["result"]["state"]
        require(second["outcome"] == "applied" and state["tick"] == 4 and state["debt_ms"] == 0
                and state["registers"] == ["8", "0", "0", "0"], "wrong original state")
        checkpoint = original.read_bytes()
        verify = run("verify", source)
        require(verify["verified"] is True and verify["state"] == state
                and verify["retained_receipts"] == 2, "wrong original verification")
        require(run("fork", source, branch) == state and fork.read_bytes() == checkpoint
                and run("verify", branch, source)["exact_reference_match"] is True,
                "fork did not reproduce the original")
        require(run("advance", branch, key, "125")
                == {"outcome": "replayed", "result": first["result"]}
                and fork.read_bytes() == checkpoint, "retained fork receipt changed its state")
        continued = run("advance", branch, "installed-smoke-branch", "50")
        restarted = run("verify", branch)
        branched = continued["result"]["state"]
        require(continued["outcome"] == "applied" and restarted["verified"] is True
                and restarted["state"] == branched and restarted["retained_receipts"] == 3
                and branched["tick"] == 5 and branched["debt_ms"] == 0
                and branched["registers"] == ["10", "0", "0", "0"]
                and fork.read_bytes() != checkpoint and original.read_bytes() == checkpoint,
                "restarted fork or preserved original differs")

    verify_binary(path, pin)
    return {
        "self_test": "passed",
        "host": {"os": platform.system(), "machine": platform.machine()},
        "original": {"tick": 4, "debt_ms": 0, "registers": [8, 0, 0, 0]},
        "fork": {"tick": 5, "debt_ms": 0, "registers": [10, 0, 0, 0]},
        "exact_initial_fork": True,
        "retained_receipt_replayed": True,
        "original_unchanged": True,
        "scope": "Local neutral runtime only; not a signature, cross-platform or domain qualification.",
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, help="already installed native executable")
    parser.add_argument("--sha256", required=True,
                        help="trusted executable hash from the verified bundle inventory")
    args = parser.parse_args()
    try:
        print(json.dumps(smoke(args.binary, args.sha256), sort_keys=True))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as error:
        parser.exit(1, f"self-test failed: {error}\n")


if __name__ == "__main__":
    main()
