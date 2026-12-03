#!/usr/bin/env python3
"""Exercise the actual Rust navigation HTTP service in a local Chromium tab."""
import argparse
from contextlib import contextmanager
import html.parser
import http.client
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import queue
import re
import subprocess
import tempfile
import threading


TIMEOUT = 15
FIXTURE = Path(__file__).resolve().parent / "fixtures/native-navigation-acceptance.html"
MEDIA = "application/vnd.simumonde.navigation-command"
SUFFIX = ".exe" if os.name == "nt" else ""


def require(condition, message):
    if not condition:
        raise ValueError(message)


@contextmanager
def navigation_server(binary, checkpoint):
    with subprocess.Popen([binary, checkpoint, "0"], stdin=subprocess.DEVNULL,
                          stdout=subprocess.PIPE) as child:
        readiness = queue.Queue(maxsize=1)
        threading.Thread(target=lambda: readiness.put(child.stdout.readline(128)),
                         daemon=True).start()
        try:
            address = readiness.get(timeout=TIMEOUT).strip()
            match = re.fullmatch(rb"127[.]0[.]0[.]1:([1-9][0-9]{0,4})", address)
            require(match, "native Rust server did not announce a loopback port")
            yield int(match[1])
        finally:
            if child.poll() is None:
                child.kill()
                child.wait(timeout=TIMEOUT)


@contextmanager
def fixture_server(rust_port):
    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def local_headers(self):
            expected_host = f"127.0.0.1:{self.server.server_port}"
            if self.headers.get_all("Host") != [expected_host]:
                self.send_error(400)
                return False
            if any(name in self.headers for name in ("Transfer-Encoding", "Upgrade", "Expect")):
                self.send_error(400)
                return False
            origins = self.headers.get_all("Origin")
            if origins is not None and origins != [f"http://{expected_host}"]:
                self.send_error(400)
                return False
            return True

        def do_GET(self):
            if not self.local_headers():
                return
            if self.path in ("/", "/?replay"):
                self.respond(200, "text/html; charset=utf-8", FIXTURE.read_bytes())
            elif self.path == "/frame":
                self.forward("GET", "/frame")
            else:
                self.send_error(404)

        def do_POST(self):
            if not self.local_headers():
                return
            if self.path != "/advance":
                self.send_error(404)
                return
            lengths = self.headers.get_all("Content-Length", [])
            length = lengths[0] if len(lengths) == 1 else ""
            if not length.isascii() or not length.isdigit() or len(length) > 3 or not 1 <= int(length) <= 256:
                self.send_error(400)
                return
            if self.headers.get_all("Content-Type") != [MEDIA]:
                self.send_error(400)
                return
            self.forward("POST", "/advance", self.rfile.read(int(length)))

        def forward(self, method, route, body=None):
            # Browser POST may supply Origin. The fixture is a narrowly
            # scoped same-origin bridge, not a bypass exposed by the app:
            # accept only this local fixture's Origin and send a fresh
            # server-to-server request with no browser/forwarded headers.
            conn = http.client.HTTPConnection("127.0.0.1", rust_port, timeout=3)
            try:
                headers = {"Content-Type": MEDIA} if body is not None else {}
                conn.request(method, route, body=body, headers=headers)
                response = conn.getresponse()
                data = response.read(8193)
                if len(data) > 8192:
                    self.send_error(502)
                    return
                self.respond(response.status, response.getheader("Content-Type", "application/octet-stream"), data)
            except (OSError, http.client.HTTPException):
                self.send_error(502)
            finally:
                conn.close()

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
            worker.join(timeout=TIMEOUT)


class DomResult(html.parser.HTMLParser):
    def __init__(self):
        super().__init__()
        self.in_result = False
        self.status = None
        self.content = []

    def handle_starttag(self, tag, attrs):
        if tag == "output" and dict(attrs).get("id") == "result":
            self.status = dict(attrs).get("data-status")
            self.in_result = True

    def handle_data(self, data):
        if self.in_result:
            self.content.append(data)

    def handle_endtag(self, tag):
        if tag == "output":
            self.in_result = False


def browser_run(browser, profile, url):
    flags = ["--headless", "--no-first-run", "--disable-background-networking",
             "--disable-component-update", "--disable-sync", "--disable-extensions",
             "--no-proxy-server", "--dump-dom", "--virtual-time-budget=7000",
             f"--user-data-dir={profile}"]
    run = subprocess.run([browser, *flags, url], capture_output=True, timeout=TIMEOUT)
    require(run.returncode == 0, run.stderr.decode(errors="replace")[-2000:] or "browser launch failed")
    dom = DomResult()
    dom.feed(run.stdout.decode("utf-8"))
    require(dom.status == "passed", f"browser did not pass: {''.join(dom.content)}")
    return json.loads("".join(dom.content))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--browser", required=True, type=Path)
    parser.add_argument("--bin-dir", required=True, type=Path)
    args = parser.parse_args()
    browser = args.browser.resolve()
    bin_dir = args.bin_dir.resolve()
    try:
        with tempfile.TemporaryDirectory(prefix="simumonde-navigation-browser-") as root:
            root = Path(root)
            checkpoint = root / "demo.session"
            subprocess.run([bin_dir / ("simumonde-mobility" + SUFFIX), "session-init", checkpoint],
                           check=True, stdout=subprocess.DEVNULL, timeout=TIMEOUT)
            server = bin_dir / ("simumonde-navigation-http" + SUFFIX)
            with navigation_server(server, checkpoint) as port, fixture_server(port) as url:
                first = browser_run(browser, root / "first", url)
            committed = checkpoint.read_bytes()
            with navigation_server(server, checkpoint) as port, fixture_server(port) as url:
                replay = browser_run(browser, root / "replay", url + "/?replay")
                require(committed == checkpoint.read_bytes(), "browser replay or conflict changed disk state")
            require(first["after"] == replay["before"] == replay["after"], "browser positions differ across restart")
            require(first["applied"] == replay["applied"] and replay["conflict"] == 409, "receipt mismatch after restart")
    except (OSError, ValueError, KeyError, queue.Empty, subprocess.SubprocessError) as error:
        parser.exit(1, f"native navigation browser acceptance failed: {error}\n")
    print(json.dumps({"first": first, "replay": replay}, sort_keys=True))


if __name__ == "__main__":
    main()
