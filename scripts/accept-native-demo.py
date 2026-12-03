#!/usr/bin/env python3
"""Verify the extracted pre-V1 demo bundle and run its restart acceptance."""
import argparse
from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import queue
import re
import subprocess
import tempfile
import threading


SUFFIX = ".exe" if os.name == "nt" else ""
BINARIES = ("simumonde-clock", "simumonde-clock-http", "simumonde-clock-client", "simumonde-mobility")
ASSETS = {"QUICKSTART.md", "accept-native-demo.py"} | {f"bin/{name}{SUFFIX}" for name in BINARIES}
TIMEOUT = 8


def check(condition, message):
    if not condition:
        raise ValueError(message)


def verify_bundle(bundle):
    checked = set()
    for row in (bundle / "SHA256SUMS").read_text(encoding="ascii").splitlines():
        digest, member = row.split("  ", 1)
        check(member in ASSETS and member not in checked, f"invalid manifest member: {member!r}")
        actual = hashlib.sha256()
        with (bundle / member).open("rb") as source:
            for chunk in iter(lambda: source.read(1024 * 1024), b""):
                actual.update(chunk)
        check(actual.hexdigest() == digest, f"checksum mismatch: {member}")
        checked.add(member)
    check(checked == ASSETS, "manifest omits expected members")


@contextmanager
def server(binary, checkpoint):
    with subprocess.Popen([binary, checkpoint, "0"], stdin=subprocess.DEVNULL,
                          stdout=subprocess.PIPE, stderr=subprocess.DEVNULL) as child:
        readiness = queue.Queue(maxsize=1)
        threading.Thread(target=lambda: readiness.put(child.stdout.readline(128)),
                         daemon=True).start()
        try:
            address = readiness.get(timeout=TIMEOUT).strip()
            match = re.fullmatch(rb"127[.]0[.]0[.]1:([1-9][0-9]{0,4})", address)
            check(match, "HTTP server did not announce a loopback port")
            yield match[1].decode("ascii")
        finally:
            if child.poll() is None:
                child.kill()
                child.wait(timeout=TIMEOUT)


def run(binary, *args, fail=False):
    result = subprocess.run([binary, *args], check=False, capture_output=True, timeout=TIMEOUT)
    if fail:
        check(result.returncode != 0 and not result.stdout, "expected command failure without stdout")
        return result.stderr
    check(result.returncode == 0 and not result.stderr,
          f"{binary.name} failed: {result.stderr.decode(errors='replace')}")
    return result.stdout


def accept(bundle, scratch):
    clock, http, client, mobility = [bundle / "bin" / (name + SUFFIX) for name in BINARIES]
    saved_clock = scratch / "clock checkpoint"
    check(json.loads(run(clock, "init", saved_clock))["counters"]["ticks"] == 0, "clock did not start at tick 0")
    with server(http, saved_clock) as port:
        first = run(client, "advance", port, "demo-clock-00001", "650")
        check(json.loads(first) == {"ticks": 4}, "initial advancement did not run four ticks")
        check(json.loads(run(client, "pause", port, "demo-clock-00002", "1000")) == {"ticks": 0},
              "paused clock advanced")
    before = saved_clock.read_bytes()
    with server(http, saved_clock) as port:
        check(run(client, "advance", port, "demo-clock-00001", "650") == first,
              "restarted clock did not replay the exact reply")
        check(b"HTTP 409" in run(client, "advance", port, "demo-clock-00001", "651", fail=True),
              "changed command did not produce HTTP 409")
        check(saved_clock.read_bytes() == before, "replay or conflict modified the clock checkpoint")
        check(json.loads(run(client, "status", port))["debt_ms"] == 250, "restart did not preserve debt")
        check(json.loads(run(client, "advance", port, "demo-clock-00003", "50")) == {"ticks": 3},
              "clock did not consume remaining debt on resume")

    saved_move = scratch / "mobility checkpoint"
    prefix = run(mobility, "save", saved_move, "8")
    before = saved_move.read_bytes()
    suffix = run(mobility, "resume-file", saved_move, "16")
    uninterrupted = run(mobility, "run", "24")
    check(prefix + suffix == uninterrupted, "restarted mobility trajectory differs")
    rows = uninterrupted.splitlines()
    initial_x = float(rows[1].split(b"\t")[2])
    final_x = float(rows[-1].split(b"\t")[2])
    check(abs(final_x - initial_x - 30) < 0.001, "fixture agent did not actually move 30 units")
    check(saved_move.read_bytes() == before, "observing resumed movement changed the checkpoint")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bundle-dir", type=Path, default=Path(__file__).resolve().parent)
    args = parser.parse_args()
    bundle = args.bundle_dir.resolve()
    try:
        verify_bundle(bundle)
        with tempfile.TemporaryDirectory(prefix="simumonde-demo-accept-") as directory:
            accept(bundle, Path(directory))
    except (OSError, ValueError, KeyError, queue.Empty, subprocess.SubprocessError) as error:
        parser.exit(1, f"demo acceptance failed: {error}\n")
    print("Native demo acceptance passed: clock restart/replay and mobility restart match.")


if __name__ == "__main__":
    main()
