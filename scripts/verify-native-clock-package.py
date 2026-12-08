#!/usr/bin/env python3
"""Verify and accept a freshly built clock-only archive, offline."""
import argparse
from contextlib import contextmanager
import hashlib
import io
import json
import os
from pathlib import Path
import queue
import re
import subprocess
import tarfile
import tempfile
import threading


NAMES = ("simumonde-clock", "simumonde-clock-http", "simumonde-clock-client")
ARCHIVE_LIMIT = 128 * 1024 * 1024


def require(condition, message):
    if not condition:
        raise ValueError(message)


def stage(archive, expected_sha, scratch, extension):
    """Check against an independently supplied digest, then stage fixed members."""
    paths = {f"bin/{name}{extension}" for name in NAMES}
    with archive.open("rb") as source:
        payload = source.read(ARCHIVE_LIMIT + 1)
    require(len(payload) <= ARCHIVE_LIMIT, "clock archive exceeds size limit")
    require(hashlib.sha256(payload).hexdigest() == expected_sha, "archive digest mismatch")
    # Parse the same immutable bytes we just verified, not a second file read.
    with tarfile.open(fileobj=io.BytesIO(payload), mode="r:") as package:
        members = {}
        for member in package:
            require(member.name in paths | {"SHA256SUMS"} and member.name not in members
                    and member.isfile(), "unexpected clock archive member")
            require(member.size > 0, "empty clock archive member")
            members[member.name] = member
        require(members.keys() == paths | {"SHA256SUMS"}, "missing clock archive member")
        manifest = members["SHA256SUMS"]
        require(manifest.size <= 1024, "oversize clock manifest")
        expected = {}
        for line in package.extractfile(manifest).read().decode("ascii").splitlines():
            digest, name = line.split("  ", 1)
            require(name in paths and name not in expected, "unexpected manifest row")
            expected[name] = digest
        require(expected.keys() == paths, "incomplete clock manifest")
        data = {name: package.extractfile(members[name]).read() for name in sorted(paths)}
        for name, blob in data.items():
            require(hashlib.sha256(blob).hexdigest() == expected[name],
                    f"member digest mismatch: {name}")
    (scratch / "bin").mkdir()
    for name, blob in data.items():
        path = scratch / name
        with path.open("xb") as f:
            f.write(blob)
        path.chmod(0o700)


TIMEOUT = 15


def invoke(binary, *args, data=None, error=None):
    child = subprocess.run([binary, *args], input=data, capture_output=True, timeout=TIMEOUT)
    if error is not None:
        require(child.returncode != 0 and not child.stdout and error in child.stderr,
                "clock did not report the expected rejection")
    else:
        require(child.returncode == 0 and not child.stderr,
                f"{binary.name} did not complete successfully: {child.stderr!r}")
    return child.stdout


@contextmanager
def server(binary, checkpoint):
    with subprocess.Popen([binary, checkpoint, "0"], stdin=subprocess.DEVNULL,
                          stdout=subprocess.PIPE, stderr=subprocess.DEVNULL) as child:
        readiness = queue.Queue(maxsize=1)
        reader = threading.Thread(target=lambda: readiness.put(child.stdout.readline(128)),
                                  daemon=True)
        reader.start()
        try:
            address = readiness.get(timeout=TIMEOUT).strip()
            port = re.fullmatch(rb"127[.]0[.]0[.]1:([1-9][0-9]{0,4})", address)
            require(port and int(port[1]) <= 65535, "clock owner did not announce loopback")
            yield port[1].decode("ascii")
        finally:
            if child.poll() is None:
                child.kill()
            child.wait(timeout=TIMEOUT)
            reader.join(timeout=TIMEOUT)


def accept(scratch, extension):
    clock, owner, client = [scratch / "bin" / (name + extension) for name in NAMES]
    shared, reference = (scratch / name for name in ("shared clock", "reference clock"))
    invoke(clock, "init", shared)
    invoke(clock, "init", reference)
    first, pause, last = "packaged-clock-00001", "packaged-clock-00002", "packaged-clock-00003"
    with server(owner, shared) as a, server(owner, shared) as b:
        require(a != b, "clock owners must be independent processes")
        initial = invoke(client, "advance", a, first, "650")
        require(json.loads(initial) == {"ticks": 4}, "first owner did not run four ticks")
        paused = invoke(client, "pause", b, pause, "1000")
        require(json.loads(paused) == {"ticks": 0}, "second owner lost paused semantics")
        resumed = invoke(clock, "script-atomic", shared, data=f"advance {last} 50\n".encode())
        require(json.loads(resumed)["ticks"] == 3, "CLI did not consume saved debt")
        require(json.loads(invoke(client, "status", a))["ticks"] == 7,
                "first owner did not observe the CLI publication")
    final = shared.read_bytes()
    with server(owner, shared) as fresh:
        require(invoke(client, "advance", fresh, first, "650") == initial,
                "restart did not replay the exact first success")
        require(invoke(client, "pause", fresh, pause, "1000") == paused,
                "restart did not replay the exact paused success")
        require(json.loads(invoke(client, "advance", fresh, last, "50")) == {"ticks": 3},
                "restart did not replay the CLI success")
        invoke(client, "advance", fresh, last, "51", error=b"HTTP 409")
        require(shared.read_bytes() == final, "replay or conflict replaced the checkpoint")
    rows = f"advance {first} 650\npause {pause} 1000\nadvance {last} 50\n".encode()
    invoke(clock, "script", reference, data=rows)
    require(reference.read_bytes() == final, "mixed writers differ from sequential CLI bytes")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--expected-sha256", required=True)
    args = parser.parse_args()
    try:
        with tempfile.TemporaryDirectory(prefix="simumonde-clock-") as directory:
            extension = ".exe" if os.name == "nt" else ""
            scratch = Path(directory)
            stage(args.archive, args.expected_sha256, scratch, extension)
            accept(scratch, extension)
    except (OSError, EOFError, KeyError, ValueError, queue.Empty, subprocess.SubprocessError, tarfile.TarError) as error:
        parser.exit(1, f"clock package verification failed: {error}\n")
    print("Clock-only package accepted: mixed owners, seven ticks, three retained receipts.")


if __name__ == "__main__":
    main()
