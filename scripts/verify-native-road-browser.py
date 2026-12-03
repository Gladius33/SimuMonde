#!/usr/bin/env python3
"""Exercise the native road HTTP service directly in a sandboxed Chromium tab."""
import argparse
from contextlib import contextmanager
import json
import os
from pathlib import Path
import queue
import re
import runpy
import subprocess
import tempfile
import threading


SCRIPTS = Path(__file__).resolve().parent
SUFFIX = ".exe" if os.name == "nt" else ""


@contextmanager
def native_server(binary, checkpoint, *options):
    with subprocess.Popen([binary, checkpoint, "0", *options],
                          stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as child:
        readiness = queue.Queue(maxsize=1)
        threading.Thread(target=lambda: readiness.put(child.stdout.readline(128)),
                         daemon=True).start()
        try:
            address = readiness.get(timeout=8).strip()
            if not re.fullmatch(rb"127[.]0[.]0[.]1:[1-9][0-9]{0,4}", address):
                raise ValueError("native server did not announce an IPv4 loopback address")
            yield "http://" + address.decode("ascii")
        finally:
            if child.poll() is None:
                child.kill()
                child.wait(timeout=8)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--browser", required=True, type=Path)
    parser.add_argument("--bin-dir", required=True, type=Path)
    args = parser.parse_args()
    browser = args.browser.resolve()
    bin_dir = args.bin_dir.resolve()
    server = bin_dir / ("simumonde-navigation-http" + SUFFIX)
    browser_run = runpy.run_path(str(SCRIPTS / "verify-native-navigation-browser.py"))["browser_run"]
    try:
        with tempfile.TemporaryDirectory(prefix="simumonde-native-road-browser-") as directory:
            root = Path(directory)
            checkpoint = root / "demo.receipts"
            subprocess.run([bin_dir / ("simumonde-mobility" + SUFFIX),
                            "session-init", checkpoint], check=True,
                           stdout=subprocess.DEVNULL, timeout=8)
            with native_server(server, checkpoint, "--road-acceptance-page") as url:
                first = browser_run(browser, root / "close", url + "/road-acceptance")
            with native_server(server, checkpoint, "--road-acceptance-page") as url:
                reopened = browser_run(browser, root / "reopen", url + "/road-acceptance?reopen")
        if first["after"] != reopened["before"] or reopened["after"] != first["before"]:
            raise ValueError("the road state did not survive restart and reopen")
        if first["receipt"] != reopened["replay"]:
            raise ValueError("the original closure receipt did not survive restart and reopen")
    except (OSError, ValueError, KeyError, queue.Empty, subprocess.SubprocessError) as error:
        parser.exit(1, f"native road browser acceptance failed: {error}\n")
    print(json.dumps({"close": first, "reopen": reopened}, sort_keys=True))


if __name__ == "__main__":
    main()
