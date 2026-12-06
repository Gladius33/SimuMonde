#!/usr/bin/env python3
"""Capture or recompute a fictional two-provider quiet study via authenticated local HTTP."""
import argparse
from http.client import HTTPConnection
import json
import os
from pathlib import Path
import re
import secrets
import selectors
import signal
import subprocess
import sys
import tempfile
import time
from typing import Callable, NamedTuple

from quiet_pair_contract import REQUEST_CAP, RESULT_CAP, check_pair, check_ready, plan_offsets
from study_inputs import MAX_BINARY, SHA_RE, digest, read_regular, require, snapshot_data, unique_object

SCHEMA = "simumonde-fictional-independent-quiet-receipt-v1"
INTENT = "independent-provider-observations-not-clinical-validation"
LIMIT = 32768
CONTENT = "application/vnd.simumonde.scenario+tsv"
PREFIX = "/v1/synthetic/independent/"
NATIVE = ("rust", "pulse", "biogears", "data", "biogears_libdir",
          "rust_sha256", "pulse_sha256", "biogears_sha256", "manifest_sha256")
FIXED_LIBS = {
    "libbiogears.so.8.2": "7eed601dcc64335b030c7d1f0681ce062f969cdbe3a5d7c1f826ff8fce5cb836",
    "libbiogears_cdm.so.8.2": "fecac82c17eab1e2c37e4e20c48522fd89ab4c66ef5cb8c7df326aaf2a59c318",
    "libbiogears_io.so.8.2": "119045e227f71d3dd94e405289b667e29414dabe7b1d98ddee1d038ce17c3194",
}



class Contract(NamedTuple):
    schema: str
    scope: str
    request: Callable
    ready: Callable
    result: Callable


QUIET = Contract(SCHEMA,INTENT,plan_offsets,check_ready,check_pair)


def canonical(value):
    return (json.dumps(value, sort_keys=True, ensure_ascii=True, separators=(",", ":"), allow_nan=False)
            + "\n").encode("ascii")


def pins(args):
    chosen = [getattr(args, field) is not None for field in NATIVE]
    if args.action == "verify":
        require(not any(chosen), "offline verification accepts no native paths or pins")
        return None
    require(all(chosen), "explicit native paths and trusted digests are all required")
    result = {key: getattr(args, key) for key in ("rust_sha256", "pulse_sha256",
                                                "biogears_sha256", "manifest_sha256")}
    require(all(SHA_RE.fullmatch(value) for value in result.values()), "invalid trusted native digest")
    result["biogears_libraries_sha256"] = digest(canonical(FIXED_LIBS))
    return result


def frozen_copy(source, destination, expected, limit, mode):
    raw = read_regular(source, limit)
    require(digest(raw) == expected, "wrong expected native file digest")
    with destination.open("xb") as file:
        file.write(raw)
    destination.chmod(mode)


def snapshot(args, root, wanted):
    paths = {}
    for key in ("rust", "pulse", "biogears"):
        target = root / key
        frozen_copy(getattr(args, key), target, wanted[f"{key}_sha256"], MAX_BINARY, 0o500)
        paths[key] = target
    libs = root / "biogears-libs"
    libs.mkdir(mode=0o700)
    for name, known in FIXED_LIBS.items():
        frozen_copy(args.biogears_libdir / name, libs / name, known, 16*1024*1024, 0o400)
    manifest, _ = snapshot_data(args.data, root / "pulse-data")
    require(manifest == wanted["manifest_sha256"], "wrong trusted Pulse data manifest")
    work = root / "biogears-work"
    work.mkdir(mode=0o700)
    return [paths["rust"], "serve-local-both", "0", "2", paths["pulse"], root / "pulse-data",
            paths["biogears"], work], libs


def response(port, token, endpoint, request):
    require(endpoint in ("study-check", "run"), "unexpected local operation")
    connection = HTTPConnection("127.0.0.1", port, timeout=240)
    try:
        connection.request("POST", PREFIX+endpoint, request,
                           {"Content-Type": CONTENT, "Authorization": "Bearer "+token})
        reply = connection.getresponse()
        output = reply.read(RESULT_CAP+1)
        require(reply.status == 200 and reply.getheader("Cache-Control") == "no-store"
                and 0 < len(output) <= RESULT_CAP and reply.getheader("Content-Length") == str(len(output)),
                "independent API did not return one complete bounded successful response")
        return output
    finally:
        connection.close()



def startup_line(stream, timeout=5):
    raw = bytearray()
    frontier = time.monotonic()+timeout
    with selectors.DefaultSelector() as selector:
        selector.register(stream, selectors.EVENT_READ)
        while b"\n" not in raw:
            remaining = frontier-time.monotonic()
            require(remaining > 0 and bool(selector.select(remaining)), "paired local listener did not start")
            chunk = os.read(stream.fileno(), 128-len(raw))
            require(bool(chunk), "paired local listener closed during startup")
            raw.extend(chunk)
            require(len(raw) < 128, "unbounded listener startup line")
    return bytes(raw)


def run_pair(args, request, wanted, contract=QUIET):
    contract.request(request)
    require(sys.platform.startswith("linux"), "native paired capture is qualified on Linux only")
    token = secrets.token_hex(16)
    with tempfile.TemporaryDirectory(prefix="simumonde-quiet-pair-") as directory:
        root = Path(directory)
        argv, libs = snapshot(args, root, wanted)
        env = {"PATH":"/no-tool-path", "HOME":str(root), "TMPDIR":str(root),
               "LC_ALL":"C", "LD_LIBRARY_PATH":str(libs)}
        with subprocess.Popen(argv, cwd=root, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=subprocess.DEVNULL, start_new_session=True) as server:
            try:
                server.stdin.write(token.encode("ascii")+b"\n")
                server.stdin.close()
                lead = startup_line(server.stdout)
                match = re.fullmatch(rb"simumonde-local-http-v1\t127\.0\.0\.1:([1-9][0-9]{0,4})\n", lead)
                require(match is not None and 0 < int(match[1]) <= 65535, "unexpected local listener address")
                port = int(match[1])
                contract.ready(response(port, token, "study-check", request))
                output = response(port, token, "run", request)
                contract.result(request, output)
                require(server.wait(timeout=10) == 0, "paired local listener did not close cleanly")
                require(not any((root/"biogears-work").iterdir()), "unexpected native work artifacts")
                return output
            finally:
                if server.poll() is None:
                    try:
                        os.killpg(server.pid, signal.SIGKILL)
                    except ProcessLookupError:
                        pass


def record(request, output, wanted, contract=QUIET):
    evidence = contract.result(request, output)
    return canonical({"schema":contract.schema, "scope":contract.scope, "request":request.decode("ascii"),
                      "request_sha256":digest(request), "paired_api":output.decode("ascii"),
                      "paired_api_sha256":digest(output), "inputs":wanted, **evidence})


def verified(raw, expected, contract=QUIET):
    require(SHA_RE.fullmatch(expected) and digest(raw) == expected, "wrong trusted receipt digest")
    item = json.loads(raw, object_pairs_hook=unique_object)
    request = item["request"].encode("ascii")
    output = item["paired_api"].encode("ascii")
    wanted = item["inputs"]
    require(type(wanted) is dict and set(wanted) == {"rust_sha256", "pulse_sha256", "biogears_sha256",
                    "manifest_sha256", "biogears_libraries_sha256"} and
            all(type(value) is str and SHA_RE.fullmatch(value) for value in wanted.values()) and
            wanted["biogears_libraries_sha256"] == digest(canonical(FIXED_LIBS)), "unknown receipt provenance")
    require(raw == record(request, output, wanted, contract), "receipt bytes or derived evidence do not match")
    return request, output, wanted


def publish(dest, body):
    tmp = None
    try:
        with tempfile.NamedTemporaryFile(dir=dest.parent, delete=False) as file:
            tmp = Path(file.name)
            file.write(body)
            file.flush()
            os.fsync(file.fileno())
        os.link(tmp, dest)
    finally:
        if tmp is not None:
            tmp.unlink(missing_ok=True)


def run(args, contract=QUIET):
    wanted = pins(args)
    if args.action == "capture":
        require(args.request is not None and args.receipt_sha256 is None,
                "capture requires a request and a fresh receipt path only")
        require(not os.path.lexists(args.receipt), "receipt output already exists")
        request = read_regular(args.request, REQUEST_CAP)
        output = run_pair(args, request, wanted, contract)
        raw = record(request, output, wanted, contract)
        publish(args.receipt, raw)
    else:
        require(args.request is None and args.receipt_sha256, "verification requires a known receipt digest")
        raw = read_regular(args.receipt, LIMIT)
        request, output, expected = verified(raw, args.receipt_sha256, contract)
        if args.action == "recompute":
            require(wanted == expected, "operator inputs do not match receipt provenance")
            require(run_pair(args, request, wanted, contract) == output, "fresh independent observations differ")
    return canonical({"status":args.action, "receipt_sha256":digest(raw), **contract.result(request, output),
                      "native_executed":args.action != "verify",
                      "providers_combined":False, "clinical_validation":False})


def main(contract=QUIET, description=None):
    parser = argparse.ArgumentParser(description=description or __doc__)
    parser.add_argument("action", choices=("capture","verify","recompute"))
    parser.add_argument("receipt", type=Path)
    parser.add_argument("--request", type=Path)
    parser.add_argument("--receipt-sha256")
    for option in ("rust","pulse","biogears","data","biogears-libdir"):
        parser.add_argument(f"--{option}", type=Path)
    for option in ("rust","pulse","biogears","manifest"):
        parser.add_argument(f"--{option}-sha256")
    args = parser.parse_args()
    try:
        output = run(args, contract)
    except (OSError, ValueError, TypeError, AttributeError, KeyError, subprocess.SubprocessError) as error:
        parser.exit(2, f"paired study refused: {error}\n")
    sys.stdout.buffer.write(output)


if __name__ == "__main__":
    main()
