#!/usr/bin/env python3
"""Install or smoke-test a local synthetic API candidate without Git, Cargo or Rust."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from http.client import HTTPConnection
import hmac
import importlib.util
import json
import os
from pathlib import Path
import re
import secrets
import stat
import subprocess
import sys
import tarfile
import tempfile

sys.dont_write_bytecode = True
_spec = importlib.util.spec_from_file_location(
    "_p01_api_verifier", Path(__file__).with_name("verify-p01-api-runtime.py")
)
VERIFY = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(VERIFY)
FORMAT, PACKAGE = VERIFY.FORMAT, VERIFY.PACKAGE
require = VERIFY.require

FIXTURE = (
    b"simumonde-synthetic-observations-v1\nprofile\tmale\t35\t1.78\t75\n"
    b"request\texercise\t0.15\t10000\nobserve\ttidal-volume\n"
)
CHECK = (
    b"simumonde-request-check-v1\tpulse-4.4.0\tobservations\tcontract-only\tnot-executed\n"
    b"selected\ttidal-volume\tmL\n"
)


def installed_files(directory, expected_sha, revision, libc):
    require(stat.S_ISDIR(directory.lstat().st_mode), "expected a real installed directory")
    permitted = FORMAT.expected_members(PACKAGE.PROGRAM)
    with os.scandir(directory) as entries:
        names = {entry.name for _, entry in zip(range(5), entries)}
    require(names == set(permitted), "installed directory does not match the candidate")
    contents = {
        name: FORMAT.read_regular(directory / name, limit) for name, limit in permitted.items()
    }
    raw = FORMAT.canonical_archive(contents, PACKAGE.PROGRAM)
    require(hmac.compare_digest(FORMAT.sha256(raw), expected_sha),
            "installed contents do not reproduce the trusted archive")
    return VERIFY.verify_files(contents, revision, libc), contents


def test_local_runtime(program, work):
    env = {"PATH": "/does-not-exist", "LC_ALL": "C", "HOME": str(work)}
    args = [program, "request-stdin", "check", "pulse-4.4.0"]
    check = subprocess.run(args, cwd=work, env=env, input=FIXTURE, capture_output=True,
                           timeout=10, check=True)
    require(check.stdout == CHECK and not check.stderr, "installed stdin contract did not match")

    token = secrets.token_hex(16)
    args = [program, "serve-local", "pulse-4.4.0", "0", "3"]
    with subprocess.Popen(args, cwd=work, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE) as child:
        try:
            child.stdin.write(token.encode("ascii") + b"\n")
            child.stdin.close()
            with ThreadPoolExecutor(max_workers=1) as pool:
                startup = pool.submit(child.stdout.readline, 128)
                try:
                    record = startup.result(timeout=5).decode("ascii").strip()
                except Exception:
                    child.kill()
                    raise
            label, address = record.split("\t")
            host, port = address.split(":")
            require((label, host) == ("simumonde-local-http-v1", "127.0.0.1"), "unsafe or invalid address")

            def send(path, authorized=True):
                connection = HTTPConnection(host, int(port), timeout=5)
                headers = {"Host": address, "Content-Type": "application/vnd.simumonde.scenario+tsv"}
                if authorized:
                    headers["Authorization"] = "Bearer " + token
                try:
                    connection.request("POST", "/v1/synthetic/" + path, FIXTURE, headers)
                    response = connection.getresponse()
                    return response.status, response.read(8193)
                finally:
                    connection.close()

            require(send("check", False) == (403, b"simumonde-request-error-v1\ttoken-required\n"),
                    "installed HTTP transport did not require its token")
            require(send("check") == (200, CHECK), "installed HTTP and stdin contracts disagree")
            require(send("run") == (503, b"simumonde-request-error-v1\tnative-disabled\n"),
                    "installed output implied a native run without a provider")
            require(child.wait(timeout=5) == 0 and not child.stderr.read(1024), "unclean API process exit")
        finally:
            if child.poll() is None:
                child.kill()
    return {"loopback_preflight_matches_stdin": True, "missing_token_refused": True,
            "native_provider_disabled_without_configuration": True}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_subparsers(dest="operation", required=True)
    install = modes.add_parser("install")
    install.add_argument("archive", type=Path)
    install.add_argument("--install-dir", type=Path, required=True)
    smoke = modes.add_parser("smoke")
    smoke.add_argument("--install-dir", type=Path, required=True)
    for mode in (install, smoke):
        VERIFY.add_trust_arguments(mode)
    args = parser.parse_args()
    try:
        require(re.fullmatch(r"[a-f0-9]{64}", args.expect_sha256), "expected a lowercase archive SHA-256")
        PACKAGE.validate_revision(args.expect_revision)
        libc = VERIFY.host_libc()
        if args.operation == "install":
            manifest, files = VERIFY.verified_archive(args.archive, args.expect_sha256, args.expect_revision, libc)
            FORMAT.write_members(args.install_dir, files, PACKAGE.PROGRAM)
            status = {"installed": True, "executed": False}
        else:
            manifest, files = installed_files(args.install_dir, args.expect_sha256, args.expect_revision, libc)
            with tempfile.TemporaryDirectory(prefix="simumonde-api-installed-test-") as directory:
                private = Path(directory) / "runtime"
                FORMAT.write_members(private, files, PACKAGE.PROGRAM)
                status = test_local_runtime(private / PACKAGE.PROGRAM, private)
            status |= {"installed": True, "executed": True}
    except (OSError, ValueError, KeyError, TypeError, tarfile.TarError, subprocess.SubprocessError) as error:
        parser.exit(1, f"local API {args.operation} refused: {error}\n")
    print(json.dumps(manifest | status | {"archive_sha256": args.expect_sha256,
                                         "host_gnu_libc": libc}, sort_keys=True))


if __name__ == "__main__":
    main()
