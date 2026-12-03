#!/usr/bin/env python3
"""Exercise the actual receipt-backed Rust navigation and payroll in Chromium."""
import argparse
from contextlib import contextmanager
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import runpy
import subprocess
import tempfile
import threading


SCRIPTS = Path(__file__).resolve().parent
FIXTURE = SCRIPTS / "fixtures/native-navigation-market-acceptance.html"
MEDIA = "application/vnd.simumonde.fixture-command"
SUFFIX = ".exe" if os.name == "nt" else ""
COMMANDS = {
    b"payroll": ("joined-browser-01", "29100"),
    b"later": ("joined-browser-02", "29101"),
    b"conflict": ("joined-browser-01", "29101"),
}
COMMAND_LENGTHS = {str(len(command)) for command in COMMANDS}


def require(condition, message):
    if not condition:
        raise ValueError(message)


@contextmanager
def fixture_server(binary, checkpoint):
    fixture = FIXTURE.read_bytes()
    serial = threading.Lock()

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def local_headers(self):
            host = f"127.0.0.1:{self.server.server_port}"
            origins = self.headers.get_all("Origin")
            if self.headers.get_all("Host") != [host] or (origins is not None and origins != [f"http://{host}"]):
                self.send_error(400)
                return False
            if any(name in self.headers for name in ("Transfer-Encoding", "Upgrade", "Expect")):
                self.send_error(400)
                return False
            return True

        def do_GET(self):
            if not self.local_headers():
                return
            if self.path in ("/", "/?replay"):
                self.respond(200, "text/html; charset=utf-8", fixture)
            elif self.path == "/state":
                self.call("session-status")
            else:
                self.send_error(404)

        def do_POST(self):
            if not self.local_headers():
                return
            if self.path != "/command":
                self.send_error(404)
                return
            lengths = self.headers.get_all("Content-Length", [])
            length = lengths[0] if len(lengths) == 1 else ""
            if self.headers.get_all("Content-Type") != [MEDIA] or length not in COMMAND_LENGTHS:
                self.send_error(400)
                return
            try:
                payload = self.rfile.read(int(length))
            except OSError:
                self.send_error(400)
                return
            args = COMMANDS.get(payload)
            if args is None:
                self.send_error(400)
                return
            self.call("session-advance", *args)

        def setup(self):
            super().setup()
            self.connection.settimeout(4)

        def call(self, operation, *args):
            try:
                with serial:
                    child = subprocess.run([binary, operation, checkpoint, *args],
                                           capture_output=True, timeout=5)
                if child.returncode == 0 and len(child.stdout) <= 8192:
                    self.respond(200, "application/json", child.stdout)
                elif b"ConflictingPayload" in child.stderr:
                    self.respond(409, "application/json", b'{"error":"receipt conflict"}')
                else:
                    self.respond(500, "application/json", b'{"error":"native command failed"}')
            except (OSError, subprocess.SubprocessError):
                self.respond(500, "application/json", b'{"error":"cannot run native command"}')

        def respond(self, status, media, body):
            self.send_response(status)
            self.send_header("Content-Type", media)
            self.send_header("Content-Length", str(len(body)))
            self.send_header("Cache-Control", "no-store")
            self.end_headers()
            self.wfile.write(body)

    with ThreadingHTTPServer(("127.0.0.1", 0), Handler) as httpd:
        worker = threading.Thread(target=httpd.serve_forever, daemon=True)
        worker.start()
        try:
            yield f"http://127.0.0.1:{httpd.server_port}"
        finally:
            httpd.shutdown()
            worker.join(timeout=8)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--browser", required=True, type=Path)
    parser.add_argument("--bin-dir", required=True, type=Path)
    args = parser.parse_args()
    browser = args.browser.resolve()
    binary = args.bin_dir.resolve() / ("simumonde-navigation-market" + SUFFIX)
    browser_run = runpy.run_path(str(SCRIPTS / "verify-native-navigation-browser.py"))["browser_run"]
    try:
        with tempfile.TemporaryDirectory(prefix="simumonde-joined-browser-") as root:
            root = Path(root)
            checkpoint = root / "demo.receipts"
            subprocess.run([binary, "session-init", checkpoint], check=True,
                           stdout=subprocess.DEVNULL, timeout=8)
            with fixture_server(binary, checkpoint) as url:
                first = browser_run(browser, root / "first", url)
            committed = checkpoint.read_bytes()
            with fixture_server(binary, checkpoint) as url:
                replay = browser_run(browser, root / "replay", url + "/?replay")
            require(committed == checkpoint.read_bytes(), "browser replay or conflict changed disk state")
            require(first["receipt"] == replay["receipt"] and replay["conflict"] == 409, "original receipt not replayed")
            require(first["later"] == replay["before"] == replay["after"], "browser position/payroll changed on replay")
            require(first["motionText"] == replay["motionText"], "DOM movement changed on replay")
            require(first["payrollText"] == replay["payrollText"], "DOM payroll changed on replay")
    except (OSError, ValueError, KeyError, subprocess.SubprocessError) as error:
        parser.exit(1, f"joined native browser acceptance failed: {error}\n")
    print(json.dumps({"first": first, "replay": replay}, sort_keys=True))


if __name__ == "__main__":
    main()
