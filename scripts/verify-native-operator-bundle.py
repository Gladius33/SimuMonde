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
import signal
import socket
import subprocess
import sys
import tarfile
import tempfile
import threading
from urllib.error import HTTPError
from urllib.request import build_opener, ProxyHandler, Request

HERE = Path(__file__).resolve().parent
HTTP = build_opener(ProxyHandler({}))


@contextmanager
def launcher(executable, checkpoint):
    with subprocess.Popen([executable, checkpoint, "--population", "250"],
                          stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                          stderr=subprocess.DEVNULL, cwd=executable.parent) as child:
        readiness = queue.Queue(maxsize=1)
        threading.Thread(target=lambda: readiness.put(child.stdout.readline(128)),
                         daemon=True).start()
        try:
            address = readiness.get(timeout=8).strip()
            if not re.fullmatch(rb"127[.]0[.]0[.]1:[1-9][0-9]{0,4}", address):
                raise ValueError(f"launcher did not announce loopback: {address!r}")
            yield "http://" + address.decode("ascii"), child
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



def verify_signaled_reopen(executable, root):
    interrupted = root / "operator signaled checkpoint.bin"
    baseline = root / "operator direct checkpoint.bin"
    first_body = b"bundle-signal-applied-01 100"
    partial_body = b"bundle-signal-incomplete-01 100"

    def initialize(base):
        call(base, "/speed", "speed", b"bundle-signal-speed-01 8")
        first = call(base, "/advance", "navigation", first_body)
        require(call(base, "/pause", "pause", b"bundle-signal-pause-01") == {"paused": True},
                "could not establish committed paused frontier")
        saved = call(base, "/pause")
        require(saved["paused"] and saved["world_tick"] == 1, "wrong initial acknowledged tick")
        return first, saved

    def resume(base):
        require(call(base, "/resume", "pause", b"bundle-signal-resume-01") == {"paused": False},
                "packaged server would not resume")
        applied = call(base, "/advance", "navigation", partial_body)
        status = call(base, "/pause")
        require(status["world_tick"] == 2 and not status["paused"],
                "the interrupted request was not applied exactly once on retry")
        return applied, status

    with launcher(executable, interrupted) as (base, child):
        committed_reply, saved = initialize(base)
        frontier = interrupted.read_bytes()
        port = int(base.rsplit(":", 1)[1])
        header = (
            "POST /advance HTTP/1.1\r\n"
            f"Host: 127.0.0.1:{port}\r\n"
            "Content-Type: application/vnd.simumonde.navigation-command\r\n"
            f"Content-Length: {len(partial_body)}\r\n"
            "Connection: close\r\n\r\n"
        ).encode("ascii")
        with socket.create_connection(("127.0.0.1", port), timeout=2) as incoming:
            incoming.sendall(header + partial_body[:-3])
            # An incomplete framed command must not acknowledge or commit.
            incoming.settimeout(0.1)
            try:
                incoming.recv(1)
            except TimeoutError:
                pass
            else:
                raise ValueError("the packaged server answered an incomplete command")
            require(interrupted.read_bytes() == frontier,
                    "incomplete command changed the acknowledged checkpoint")
            child.send_signal(signal.SIGTERM)
            require(child.wait(timeout=8) == -signal.SIGTERM,
                    "the extracted launcher did not stop by SIGTERM")
        try:
            available = socket.create_connection(("127.0.0.1", port), timeout=1)
        except ConnectionRefusedError:
            pass
        else:
            available.close()
            raise ValueError("the signaled packaged process left a listening socket")
    require(interrupted.read_bytes() == frontier,
            "SIGTERM changed the last acknowledged checkpoint")

    with launcher(executable, interrupted) as (base, _child):
        require(call(base, "/pause") == saved and interrupted.read_bytes() == frontier,
                "same packaged executable did not reopen the committed paused frontier")
        require(call(base, "/advance", "navigation", first_body) == committed_reply,
                "the already acknowledged command did not replay after SIGTERM")
        try:
            call(base, "/advance", "navigation", b"bundle-signal-applied-01 101")
        except HTTPError as conflict:
            require(conflict.code == 409, "changed replay did not return HTTP 409")
        else:
            raise ValueError("changed replay was incorrectly accepted")
        require(interrupted.read_bytes() == frontier,
                "replay or conflict changed the acknowledged checkpoint")
        applied, resumed = resume(base)
        durable = interrupted.read_bytes()
        require(call(base, "/advance", "navigation", partial_body) == applied
                and interrupted.read_bytes() == durable, "new receipt did not replay read-only")

    with launcher(executable, baseline) as (base, _child):
        require(initialize(base) == (committed_reply, saved), "baseline frontier differed")
        require(resume(base) == (applied, resumed), "baseline continuation differed")
    require(baseline.read_bytes() == interrupted.read_bytes() == durable,
            "signaled/reopened and uninterrupted checkpoints differ")
    return {"signal": "SIGTERM", "acknowledged_tick": saved["world_tick"],
            "resumed_tick": resumed["world_tick"], "listener_closed": True,
            "conflict_status": 409, "checkpoint_sha256": digest(interrupted)}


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


def verify_paid_town(extracted, root):
    town = extracted / "bin/simumonde-town"
    paid = root / "paid town source.bin"
    receipts = root / "paid town receipt session.bin"

    def run(command, path, *values):
        return json.loads(subprocess.check_output([town, command, path, *values], timeout=8))

    initial = run("paid-init", paid)
    require(initial["payroll"]["farm"]["resident_2_due"] == 3,
            "paid fixture lacks its initial indexed claim")
    run("paid-capacity", paid, "workplace=close", "central-market=close")
    source = paid.read_bytes()
    run("paid-receipt-init", receipts, paid)
    key = "extracted-paid-first-01"
    early = run("paid-receipt-advance", receipts, key, "1")
    require(early["outcome"] == "applied" and early["state"]["residents"][1]["wallet"] == 3
            and early["state"]["payroll"]["farm"]["resident_2_due"] == 1,
            "native payroll did not credit the live household wallet")
    late = run("paid-receipt-advance", receipts, "extracted-paid-second-01", "9")
    after = late["state"]
    require(late["outcome"] == "applied" and after["tick"] == 11
            and after["east"]["sales"] == 1 and after["central"]["sales"] == 0
            and after["household_transfers"] == 3 and after["residents"][1]["wallet"] == 0,
            "paid town did not spend the original wages at the east market")
    saved = receipts.read_bytes()
    replay = run("paid-receipt-advance", receipts, key, "1")
    conflict = subprocess.run([town, "paid-receipt-advance", receipts, key, "2"],
                              capture_output=True, timeout=8)
    require(replay == {"outcome": "replayed", "state": early["state"]}
            and conflict.returncode != 0 and not conflict.stdout
            and run("paid-receipt-status", receipts) == after
            and receipts.read_bytes() == saved and paid.read_bytes() == source,
            "replay modified the current state or its independent paid source")
    return {"tick": after["tick"], "household_transfers": after["household_transfers"],
            "remaining_farm_claim": after["payroll"]["farm"]["resident_2_due"],
            "replayed_tick": replay["state"]["tick"]}


def verify_regional(extracted, root, wrong_file):
    regional = extracted / "bin/simumonde-regional-fiscal"
    before = root / "regional before midnight.bin"
    boundary = root / "regional midnight.bin"
    direct = root / "regional direct.bin"

    def run(command, *args):
        return json.loads(subprocess.check_output([regional, command, *args], timeout=8))

    init = run("init", before)
    run("init", direct)
    require(init["last_period"] == 86100 and init["spent"] == [120, 120],
            "wrong initial regional fixture")
    previous = before.read_bytes()
    observed = run("advance", before, "86399")
    observed_bytes = before.read_bytes()
    require(observed["outcome"] == "observed" and observed["last_period"] == 86100
            and observed_bytes != previous and run("status", before)["latest_public"] is None,
            "regional pre-boundary observation posted funds")
    committed = run("split", before, boundary, "86400")
    snapshot = boundary.read_bytes()
    require(committed["outcome"] == "committed" and committed["last_period"] == 86400
            and committed["spent"] == [4, 5] and committed["wages_paid"] == [4, 0, 4]
            and committed["claims"] == [0, 5, 9] and committed["treasury"] == 123
            and committed["latest_public"] == {"period": 86400, "funded": 9, "levy": 2},
            "regional midnight fiscal/wage transition differs")
    run("advance", direct, "86400")
    require(direct.read_bytes() == snapshot and before.read_bytes() == observed_bytes,
            "regional split did not match a direct crossing, or modified its source")
    require(run("status", boundary)["wages_paid"] == [4, 0, 4],
            "regional wages did not survive an independent reopen")
    run("advance", boundary, "86400")
    require(boundary.read_bytes() == snapshot, "repeated midnight advance paid twice")
    wrong = wrong_file.read_bytes()
    rejected = subprocess.run([regional, "advance", wrong_file, "86400"],
                              capture_output=True, timeout=8)
    require(rejected.returncode != 0 and not rejected.stdout and wrong_file.read_bytes() == wrong,
            "regional CLI accepted or changed a navigation-console checkpoint")
    return {"last_period": committed["last_period"], "treasury": committed["treasury"],
            "wages_paid": committed["wages_paid"], "funded": committed["latest_public"]["funded"]}


def verify_joint_central(extracted, root):
    town = extracted / "bin/simumonde-regional-town"
    checkpoint = root / "joined Central before.bin"
    split = root / "joined Central boundary.bin"
    baseline = root / "joined Central baseline.bin"

    def run(*values):
        return json.loads(subprocess.check_output([town, *values], timeout=8))

    initial = run("init", checkpoint)
    run("init", baseline)
    require(initial["sim_time_s"] == 86399 and initial["central"]["stock"] == 0,
            "wrong initial joined Central fixture")
    queued = run("advance", checkpoint, "1")
    before = checkpoint.read_bytes()
    require(queued["sim_time_s"] == 86399.5 and queued["positions"][0][0] > 830
            and not queued["effects"]["served_ids"] and queued["central"]["sales"] == 0,
            "joined resident did not arrive without stock")
    crossed = run("split", checkpoint, split, "1")
    saved = split.read_bytes()
    require(crossed == run("advance", baseline, "2")
            and saved == baseline.read_bytes() and checkpoint.read_bytes() == before,
            "joined Central split differs from direct native continuation")
    require(crossed["sim_time_s"] == 86400 and crossed["treasury"] == 123
            and crossed["central"] == {"stock": 9, "cash": 191, "sales": 1}
            and crossed["wages_paid"] == [4, 0] and crossed["effects"]["served_ids"] == [1]
            and crossed["effects"]["wait_seconds"] == 0.5,
            "joined midnight wage and restock did not fund one real FIFO sale")
    later = run("advance", split, "1")
    require(later["central"] == crossed["central"] and later["wages_paid"] == crossed["wages_paid"]
            and not later["effects"]["served_ids"], "joined continuation repeated a sale or wage")
    return {"tick": crossed["tick"], "sale": crossed["central"]["sales"],
            "wages_paid": crossed["wages_paid"], "wait_seconds": crossed["effects"]["wait_seconds"]}


def verify_legacy_recovery_tools(extracted, root):
    """Run the actual extracted historical tools on a small public fixture."""
    fixture = root / "operator legacy audit"
    fixture.mkdir()
    columns = ("activity agentIds employer energy energyAcc goalX goalY health homeX homeY "
               "hunger hungerAcc jobs lastUpdate nextDecision routeCount routeCursor routeNodes "
               "social socialAcc state wallet workSeconds x y").split()
    document = {key: 0 for key in ("playerX", "playerY", "treasury", "food", "medicine",
                                   "production", "treated", "farmYield")}
    document.update(v=3, capacity=1, time=10, tickCount=1, arrays={
        key: [0] * (12 if key == "routeNodes" else 1) for key in columns
    })

    def encoded(value):
        return json.dumps(value, separators=(",", ":"), ensure_ascii=True).encode("ascii")

    base = fixture / "base.json"
    journal = fixture / "base.json.journal"
    later = fixture / "later.json"
    pins = fixture / "trusted pins.json"
    raw = encoded(document)
    predecessor = hashlib.sha256(raw).hexdigest()
    delta = {"fields": {"time": 11, "tickCount": 2}, "arrays": {}}
    entry = {"seq": 1, "prev": predecessor, "delta": delta,
             "hash": hashlib.sha256(encoded([1, predecessor, delta])).hexdigest()}
    base.write_bytes(raw)
    journal.write_bytes(encoded(entry) + b"\n")
    later.write_bytes(encoded(document | delta["fields"]))
    originals = [p.read_bytes() for p in (base, journal, later)]
    wrapper = extracted / "import-legacy-economy.py"
    args = [sys.executable, wrapper, base, "--audit-legacy-journal",
            "--legacy-journal", journal, "--expect-materialized", later]
    observed = json.loads(subprocess.check_output([*args, "--emit-audit-pins"],
                                                  cwd=extracted, timeout=15))
    require(observed["status"] == "verified" and observed["records"] == 1
            and observed["expected_bytes_matched"] and not observed["publishes_state"],
            "extracted historical audit did not verify the frozen pair")
    pins.write_bytes(encoded(observed["pins"]))
    matched = json.loads(subprocess.check_output([*args, "--expect-audit-pins", pins],
                                                 cwd=extracted, timeout=15))
    require(matched["expected_pins_matched"] and "pins" not in matched,
            "extracted historical verifier did not match trusted pins privately")
    tool = [sys.executable, extracted / "inspect-legacy-world-clock.py"]
    paired = [*tool, base, "--legacy-journal", journal, "--require-capture-pins", pins]
    inspected = subprocess.check_output(paired, cwd=extracted, timeout=30)
    bare = subprocess.check_output(
        [*tool, later, "--require-base-sha256", hashlib.sha256(originals[2]).hexdigest()],
        cwd=extracted, timeout=10,
    )
    require(inspected == bare and json.loads(inspected) == {
        "schema": "simumonde-legacy-world-clock-v1", "scope": "metadata-only",
        "version": 3, "tickCount": 2, "time": 11, "speed": 1, "paused": False,
        "defaulted": ["speed", "paused"],
    } and [p.read_bytes() for p in (base, journal, later)] == originals,
            "extracted clock inspector did not produce identical bound clock metadata")
    journal.write_bytes(b" " + originals[1])
    refused = subprocess.run(paired, cwd=extracted, capture_output=True, timeout=30)
    require(refused.returncode == 2 and not refused.stdout
            and journal.read_bytes() == b" " + originals[1]
            and base.read_bytes() == originals[0] and later.read_bytes() == originals[2]
            and pins.read_bytes() == encoded(observed["pins"]),
            "extracted clock inspector accepted or modified an unapproved capture")
    return {"pins_verified": True, "clock_metadata_only": True, "sources_unchanged": True,
            "bound_clock_reports_identical": True, "unapproved_clock_capture_refused": True}


def verify_importer(extracted, root, legacy_town_json=None):
    wrapper = extracted / "import-legacy-economy.py"
    engine = extracted / "bin/simumonde-legacy-economy-import"
    sample = extracted / "samples/legacy-economy-v3-observation.json"

    def run(file, *options):
        return json.loads(subprocess.check_output(
            [sys.executable, wrapper, file, "--engine", engine, *options], cwd=extracted, timeout=10,
        ))

    source_hash = digest(sample)
    economy = run(sample)
    require(economy["scope"] == "economy-v3" and economy["treasury"] == 5988
            and economy["central"]["stock"] == 22 and economy["wallets"] == [102, 88, 35, 47]
            and digest(sample) == source_hash, "extracted v3 wrapper did not reproduce public observation")

    result = {"public_economy_sample": True, "historical_central": None,
              "historical_recovery_tools": verify_legacy_recovery_tools(extracted, root)}
    if legacy_town_json is not None:
        source = legacy_town_json.resolve()
        checksum = digest(source)
        imported = root / "imported legacy town.bin"
        seeded = run(source, "--seed-regional-town", imported, "--known-layout", "v0.4.126-central",
                     "--fresh-local-counters")
        require(seeded["population"] == 4 and seeded["treasury"] == 124 and seeded["time"] == 86399,
                "optional historical benchmark is not the measured four-resident serializer sample")
        seed_bytes = imported.read_bytes()
        town = extracted / "bin/simumonde-regional-town"
        crossed = root / "imported boundary.bin"
        prefix = [town, "--legacy-central", str(seeded["population"])]
        advanced = json.loads(subprocess.check_output(
            [*prefix, "split", imported, crossed, "2"], cwd=extracted, timeout=10,
        ))
        require(advanced["central"] == {"stock": 9, "cash": 191, "sales": 1}
                and advanced["treasury"] == 123 and advanced["effects"]["served_ids"] == [2]
                and imported.read_bytes() == seed_bytes and digest(source) == checksum,
                "packaged v3 seed and native continuation did not preserve the source and one sale")
        restarted = json.loads(subprocess.check_output(
            [*prefix, "advance", crossed, "1"], cwd=extracted, timeout=10,
        ))
        require(restarted["central"] == advanced["central"]
                and not restarted["effects"]["served_ids"], "imported restart served twice")
        result["historical_central"] = {"tick": advanced["tick"], "treasury": advanced["treasury"]}
    return result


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
    with launcher(launch, checkpoint) as (base, _child):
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
    with launcher(launch, checkpoint) as (base, _child):
        status = call(base, "/pause")
        require(call(base, "/weather") == {"weather": "pluie"}
                and call(base, "/route/1/2")["closed_edges"] == [[1, 2]]
                and status["paused"] and status["speed"] == 8 and status["world_tick"] == 1
                and checkpoint.read_bytes() == saved, "restart did not preserve operator state")
    interruption = verify_signaled_reopen(launch, root)
    town_status = verify_town(extracted, root, checkpoint, saved)
    paid_status = verify_paid_town(extracted, root)
    regional_status = verify_regional(extracted, root, checkpoint)
    joined_status = verify_joint_central(extracted, root)
    importer_status = verify_importer(extracted, root, args.legacy_town_json)
    market = extracted / "bin/simumonde-navigation-market"
    market_file = root / "market checkpoint.bin"
    subprocess.run([market, "session-init", market_file], check=True,
                   stdout=subprocess.DEVNULL, timeout=8)
    market_read = json.loads(subprocess.check_output([market, "session-status", market_file], timeout=8))
    return {"archive": archive.name, "sha256": digest(archive), "population": 250,
            "navigation": status, "signaled_reopen": interruption,
            "town": town_status, "paid_town": paid_status,
            "regional_fiscal": regional_status, "regional_town": joined_status,
            "v3_importer": importer_status, "separate_market_read": bool(market_read)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", required=True, type=Path)
    parser.add_argument("--target", required=True)
    parser.add_argument("--legacy-town-json", type=Path, help="optional private four-resident serializer benchmark")
    args = parser.parse_args()
    try:
        with tempfile.TemporaryDirectory(prefix="simumonde-operator-package-") as directory:
            result = verify(args, Path(directory))
    except (OSError, ValueError, queue.Empty, tarfile.TarError, subprocess.SubprocessError) as error:
        parser.exit(1, f"operator bundle verification failed: {error}\n")
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
