#!/usr/bin/env python3
"""Run the private historical JavaScript browser suites; not Rust parity."""

import argparse
from contextlib import contextmanager
import hashlib
import io
import json
import os
from pathlib import Path
import secrets
import shutil
import signal
import socket
import stat
import subprocess
import sys
import tempfile
import time
import zipfile


ARCHIVE_SHA256 = "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab"
ARCHIVE_ROOT = "SimuMonde-v0.4.126"
MAX_ARCHIVE = 8 * 1024 * 1024
MAX_EXTRACTED = 16 * 1024 * 1024
MAX_MEMBER = 2 * 1024 * 1024
MAX_MEMBERS = 512
MAX_REPORT = 1024 * 1024
SUITES = (
    ("browser", "test-brave.html", "&demo=2", "navigateur-resultats.json", "0.4-Brave", 17),
    ("authority", "test-autoritaire.html", "&demo=2", "autoritaire-resultats.json", "0.4-Authority", 7),
)


class VerificationError(Exception):
    """The historical checks could not be verified."""


def extract_reference(archive, temporary):
    project = Path(__file__).resolve().parents[1]
    archive = archive.resolve(strict=True)
    if archive.is_relative_to(project) or not archive.is_file():
        raise VerificationError("use a regular private ZIP outside this repository")
    with archive.open("rb") as stream:
        raw = stream.read(MAX_ARCHIVE + 1)
    if len(raw) > MAX_ARCHIVE or hashlib.sha256(raw).hexdigest() != ARCHIVE_SHA256:
        raise VerificationError("reference ZIP exceeds its limit or does not match the known SHA-256")

    seen = set()
    total = 0
    with zipfile.ZipFile(io.BytesIO(raw)) as zipped:
        members = zipped.infolist()
        if len(members) > MAX_MEMBERS:
            raise VerificationError("too many archive entries")
        for member in members:
            directory = member.is_dir()
            raw_path = member.orig_filename.rstrip("/") if directory else member.orig_filename
            parts = raw_path.split("/")
            kind = stat.S_IFMT(member.external_attr >> 16)
            expected_kind = stat.S_IFDIR if directory else stat.S_IFREG
            if (parts[0] != ARCHIVE_ROOT or any(
                part in {"", ".", ".."} or any(char in part for char in "\\:\x00")
                for part in parts
            ) or kind not in {0, expected_kind} or raw_path in seen
                    or (len(parts) == 1 and not directory)):
                raise VerificationError("unsafe or duplicate archive entry")
            if member.file_size > MAX_MEMBER:
                raise VerificationError("archive entry exceeds extraction bound")
            total += member.file_size
            if total > MAX_EXTRACTED:
                raise VerificationError("archive exceeds total extraction bound")
            seen.add(raw_path)
            destination = temporary.joinpath(*parts)
            if directory:
                if member.file_size:
                    raise VerificationError("directory entry carries data")
                destination.mkdir(parents=True, exist_ok=True)
            else:
                destination.parent.mkdir(parents=True, exist_ok=True)
                with zipped.open(member) as source, destination.open("xb") as target:
                    remaining = member.file_size
                    while remaining:
                        chunk = source.read(min(remaining, 64 * 1024))
                        if not chunk:
                            raise VerificationError("archive entry is truncated")
                        target.write(chunk)
                        remaining -= len(chunk)
                    if source.read(1):
                        raise VerificationError("archive entry exceeds its declared length")
    return temporary / ARCHIVE_ROOT


@contextmanager
def child(args, *, log, cwd):
    # A separate POSIX session lets us clean up browser renderers as well as
    # their leader on normal exit, failed assertions, timeout or interruption.
    with log.open("wb") as stream:
        process = subprocess.Popen(
            args, cwd=cwd, stdin=subprocess.DEVNULL, stdout=stream,
            stderr=subprocess.STDOUT, start_new_session=True,
        )
        try:
            yield process
        finally:
            def stop(sig):
                try:
                    os.killpg(process.pid, sig)
                except ProcessLookupError:
                    pass

            stop(signal.SIGTERM)
            try:
                process.wait(timeout=3)
            except subprocess.TimeoutExpired:
                pass
            finally:
                # The leader may already have exited; remaining group members
                # must still be terminated before the temp directory is removed.
                stop(signal.SIGKILL)
                process.wait(timeout=3)


def loopback_port():
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as probe:
        probe.bind(("127.0.0.1", 0))
        return probe.getsockname()[1]


def wait_ready(server, log, base, timeout):
    deadline = time.monotonic() + timeout
    expected = f"SERVEUR_PRET {base}".encode()
    while time.monotonic() < deadline:
        with log.open("rb") as stream:
            if expected in stream.read(64 * 1024).splitlines():
                return
        if server.poll() is not None:
            raise VerificationError(f"collector exited before readiness (status {server.returncode})")
        time.sleep(0.1)
    raise VerificationError("collector did not become ready")


def wait_report(path, suite, browser, server, timeout):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if path.is_file():
            with path.open("rb") as stream:
                raw = stream.read(MAX_REPORT + 1)
            if len(raw) > MAX_REPORT:
                raise VerificationError(f"{suite} report exceeds its size bound")
            return json.loads(raw)
        if browser.poll() is not None or server.poll() is not None:
            raise VerificationError(f"{suite} reporter exited before submitting a result")
        time.sleep(0.1)
    raise VerificationError(f"{suite} suite timed out without a report")


def validate_report(report, suite, version, expected):
    if not isinstance(report, dict) or report.get("version") != version or report.get("fatal"):
        raise VerificationError(f"{suite} report has the wrong version or a fatal error")
    rows = report.get("results")
    if not isinstance(rows, list) or len(rows) != expected:
        raise VerificationError(f"{suite} did not report all {expected} rows")
    if any(not isinstance(row, dict) or type(row.get("ok")) is not bool
           or not isinstance(row.get("name"), str) or not row["name"].strip() for row in rows):
        raise VerificationError(f"{suite} has a malformed result row")
    names = {row["name"].strip() for row in rows}
    passed = sum(row["ok"] for row in rows)
    if len(names) != expected or type(report.get("passed")) is not int or type(report.get("failed")) is not int:
        raise VerificationError(f"{suite} has duplicate rows or malformed counts")
    if passed != expected or report["passed"] != expected or report["failed"] != 0:
        raise VerificationError(f"{suite}: {passed}/{expected} rows passed; expected all")
    return names


def verify(args):
    chromium = args.chromium.resolve(strict=True)
    if not chromium.is_file() or not os.access(chromium, os.X_OK):
        raise VerificationError("provide a Chromium-compatible executable")
    node = shutil.which("node")
    if not node:
        raise VerificationError("Node.js is required on PATH")
    with tempfile.TemporaryDirectory(prefix="simumonde-historical-browser-") as dirname:
        folder = Path(dirname)
        reference = extract_reference(args.archive, folder)
        reports = folder / "reports"
        reports.mkdir()
        port = loopback_port()
        base = f"http://127.0.0.1:{port}"
        token = secrets.token_hex(32)
        collector_args = [node, str(reference / "outils/serveur-brave.mjs"), str(port), str(reports), token]
        collector_log = folder / "collector.log"
        verified_names = set()
        with child(collector_args, log=collector_log, cwd=reference) as server:
            wait_ready(server, collector_log, base, args.timeout)
            for suite, page, extra, filename, version, expected in SUITES:
                origin = f"{base}/{page}?token={token}{extra}"
                browser_args = [
                    str(chromium), "--headless", "--disable-gpu",
                    "--disable-background-networking",
                    "--disable-dev-shm-usage",
                    f"--user-data-dir={folder / ('profile-' + suite)}",
                ]
                with child([*browser_args, origin], log=folder / f"{suite}.log", cwd=folder) as browser:
                    report = wait_report(reports / filename, suite, browser, server, args.timeout)
                    names = validate_report(report, suite, version, expected)
                if verified_names & names:
                    raise VerificationError("one result row is duplicated between the two suites")
                verified_names |= names
                print(f"{suite}: {expected}/{expected} historical JavaScript rows passed")
        print(f"Historical reference JavaScript: {len(verified_names)}/24 browser rows passed; not Rust parity.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", required=True, type=Path, help="known private reference ZIP outside Git")
    parser.add_argument("--chromium", required=True, type=Path, help="explicit local Chromium-compatible executable")
    parser.add_argument("--timeout", type=int, default=120, help="seconds per collector startup or browser suite")
    args = parser.parse_args()
    if os.name != "posix":
        parser.error("this runner currently needs POSIX process-group cleanup")
    if not 1 <= args.timeout <= 600:
        parser.error("--timeout must be between 1 and 600 seconds")

    def interrupt(_sig, _frame):
        raise KeyboardInterrupt

    signal.signal(signal.SIGTERM, interrupt)
    signal.signal(signal.SIGHUP, interrupt)
    try:
        verify(args)
    except KeyboardInterrupt:
        print("Historical browser validation interrupted.", file=sys.stderr)
        return 130
    except (VerificationError, OSError, ValueError, zipfile.BadZipFile, subprocess.TimeoutExpired) as error:
        print(f"Historical browser validation failed: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
