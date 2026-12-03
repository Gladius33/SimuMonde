#!/usr/bin/env python3
"""Verify reproducible operator archives and launch the actual extracted Linux bundle."""
import argparse
from contextlib import contextmanager
from filecmp import cmp
import hashlib
import json
from pathlib import Path
import queue
import re
import runpy
import subprocess
import tarfile
import tempfile
import threading
from urllib.request import build_opener, ProxyHandler, Request

HERE = Path(__file__).resolve().parent
HTTP = build_opener(ProxyHandler({}))


@contextmanager
def launcher(executable, checkpoint):
    with subprocess.Popen([executable, checkpoint, "--population", "250"],
                          stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                          stderr=subprocess.DEVNULL) as child:
        readiness = queue.Queue(maxsize=1)
        threading.Thread(target=lambda: readiness.put(child.stdout.readline(128)),
                         daemon=True).start()
        try:
            address = readiness.get(timeout=8).strip()
            if not re.fullmatch(rb"127[.]0[.]0[.]1:[1-9][0-9]{0,4}", address):
                raise ValueError(f"launcher did not announce loopback: {address!r}")
            yield "http://" + address.decode("ascii")
        finally:
            if child.poll() is None:
                child.kill()
                child.wait(timeout=8)


def call(base, route, kind=None, data=None):
    request = Request(base + route, data=data,
                      headers={"Content-Type": f"application/vnd.simumonde.{kind}-command"}
                      if kind else {})
    with HTTP.open(request, timeout=4) as response:
        body = response.read(64 * 1024 + 1)
    if len(body) > 64 * 1024:
        raise ValueError("unexpected oversized response")
    return body if route == "/console" else json.loads(body)


def digest(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def require(condition, cause):
    if not condition:
        raise ValueError(cause)


def verify_town(extracted, root, navigation, navigation_bytes):
    town = extracted / "bin/simumonde-town"
    checkpoint = root / "offline town.bin"
    baseline = root / "offline town baseline.bin"

    def run(command, path, *values):
        return json.loads(subprocess.check_output([town, command, path, *values], timeout=8))

    initial = run("init", checkpoint)
    require(initial["central"]["waiting"] == 1 and initial["workplace_capacity"] == 20,
            "wrong initial town workspace or central queue")
    closed = run("capacity", checkpoint, "workplace=close", "central-market=close")
    require(closed["capacity"] == {"workplace": 0, "central-market": 0, "east-market": 20}
            and closed["released_workers"] == [1]
            and closed["cancelled_waiters"] == {"central-market": 1, "east-market": 0},
            "native capacity batch did not release and cancel the expected residents")
    first = run("advance", checkpoint, "1")
    before = checkpoint.read_bytes()
    require(run("status", checkpoint) == first and checkpoint.read_bytes() == before,
            "town status did not reopen read-only")
    late = run("advance", checkpoint, "9")
    require(late["tick"] == 11 and late["central"]["sales"] == 0
            and late["east"]["sales"] == 1 and late["household_transfers"] == 3,
            "restart did not preserve the east-market reroute and transfer")
    run("init", baseline)
    run("capacity", baseline, "workplace=close", "central-market=close")
    require(run("advance", baseline, "10") == late
            and baseline.read_bytes() == checkpoint.read_bytes(),
            "split and uninterrupted town execution disagree")
    reopened = run("capacity", checkpoint, "workplace=reset", "central-market=open")
    require(all(limit == 20 for limit in reopened["capacity"].values())
            and reopened["tick"] == 11 and run("capacity", checkpoint) == reopened,
            "town capacity changes did not survive an independent reopen")
    invalid = subprocess.run([town, "init", navigation], capture_output=True, timeout=8)
    require(invalid.returncode != 0 and not invalid.stdout
            and navigation.read_bytes() == navigation_bytes,
            "town initialization modified the independent console checkpoint")
    invalid = subprocess.run([town, "status", navigation], capture_output=True, timeout=8)
    require(invalid.returncode != 0 and not invalid.stdout,
            "town status accepted an incompatible navigation checkpoint")
    return {"tick": late["tick"], "central_sales": late["central"]["sales"],
            "east_sales": late["east"]["sales"], "household_transfers": late["household_transfers"]}


def verify(args, root):
    package = runpy.run_path(str(HERE / "package-native-operator.py"))["package"]
    archive = package(args.bin_dir, root / "one", args.target)
    duplicate = package(args.bin_dir, root / "two", args.target)
    checksum = archive.with_suffix(".tar.sha256")
    prior = checksum.read_bytes()
    expected = f"{digest(archive)}  {archive.name}\n".encode("ascii")
    require(prior == expected and prior == duplicate.with_suffix(".tar.sha256").read_bytes()
            and cmp(archive, duplicate, shallow=False), "non-reproducible archive or checksum")
    try:
        package(args.bin_dir, root / "one", args.target)
    except FileExistsError:
        pass
    else:
        raise ValueError("packager clobbered an existing bundle")
    require(checksum.read_bytes() == prior and expected.startswith(digest(archive).encode("ascii")),
            "refused archive replacement still changed output")

    extracted = root / "extracted"
    with tarfile.open(archive, "r:") as stream:
        stream.extractall(extracted, filter="data")
    sums = {}
    for line in (extracted / "SHA256SUMS").read_text(encoding="ascii").splitlines():
        sha, name = line.split("  ", 1)
        sums[name] = sha
    paths = {str(p.relative_to(extracted)) for p in extracted.rglob("*") if p.is_file()}
    require(paths == sums.keys() | {"SHA256SUMS"} and
            all(digest(extracted / name) == sha for name, sha in sums.items()),
            "invalid bundled file checksum")
    checkpoint = root / "navigation checkpoint.bin"
    launch = extracted / "launch-operator"
    rejected = subprocess.run([launch, checkpoint, "--population", "1025"],
                              capture_output=True, timeout=8)
    require(rejected.returncode != 0 and not checkpoint.exists(), "invalid population created a file")
    with launcher(launch, checkpoint) as base:
        require(b"Navigation locale" in call(base, "/console"), "operator page not served")
        require(call(base, "/agents/246/25")["population"] == 250, "wrong launched population")
        call(base, "/speed", "speed", b"packaged-operator-speed-01 8")
        call(base, "/weather", "weather", b"packaged-operator-weather-01 pluie")
        call(base, "/road", "road", b"packaged-operator-road-01 1 2 close")
        call(base, "/advance", "navigation", b"packaged-operator-advance-01 100")
        paused = call(base, "/pause", "pause", b"packaged-operator-pause-01")
        require(paused == {"paused": True}, "pause was not applied")
    saved = checkpoint.read_bytes()
    refused = subprocess.run([launch, checkpoint, "--population", "1000"],
                             capture_output=True, timeout=8)
    require(refused.returncode != 0 and not refused.stdout
            and checkpoint.read_bytes() == saved, "wrong population clobbered the file")
    with launcher(launch, checkpoint) as base:
        status = call(base, "/pause")
        require(call(base, "/weather") == {"weather": "pluie"}
                and call(base, "/route/1/2")["closed_edges"] == [[1, 2]]
                and status["paused"] and status["speed"] == 8 and status["world_tick"] == 1
                and checkpoint.read_bytes() == saved, "restart did not preserve operator state")
    town_status = verify_town(extracted, root, checkpoint, saved)
    market = extracted / "bin/simumonde-navigation-market"
    market_file = root / "market checkpoint.bin"
    subprocess.run([market, "session-init", market_file], check=True,
                   stdout=subprocess.DEVNULL, timeout=8)
    market_read = json.loads(subprocess.check_output([market, "session-status", market_file], timeout=8))
    return {"archive": archive.name, "sha256": digest(archive), "population": 250,
            "navigation": status, "town": town_status, "separate_market_read": bool(market_read)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", required=True, type=Path)
    parser.add_argument("--target", required=True)
    args = parser.parse_args()
    try:
        with tempfile.TemporaryDirectory(prefix="simumonde-operator-package-") as directory:
            result = verify(args, Path(directory))
    except (OSError, ValueError, queue.Empty, tarfile.TarError, subprocess.SubprocessError) as error:
        parser.exit(1, f"operator bundle verification failed: {error}\n")
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
