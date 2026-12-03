#!/usr/bin/env python3
"""Exercise the joined Rust HTTP service directly in a sandboxed Chromium tab."""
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
def native_server(binary, checkpoint):
    with subprocess.Popen([binary, checkpoint, "0", "--acceptance-page"],
                          stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as child:
        readiness = queue.Queue(maxsize=1)
        threading.Thread(target=lambda: readiness.put(child.stdout.readline(128)),
                         daemon=True).start()
        try:
            address = readiness.get(timeout=8).strip()
            if not re.fullmatch(rb"127[.]0[.]0[.]1:[1-9][0-9]{0,4}", address):
                raise ValueError("native server did not announce an IPv4 loopback address")
            yield "http://" + address.decode("ascii") + "/acceptance"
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
    server = bin_dir / ("simumonde-navigation-market-http" + SUFFIX)
    browser_run = runpy.run_path(str(SCRIPTS / "verify-native-navigation-browser.py"))["browser_run"]
    try:
        with tempfile.TemporaryDirectory(prefix="simumonde-joined-native-http-") as directory:
            root = Path(directory)
            checkpoint = root / "demo.receipts"
            subprocess.run([bin_dir / ("simumonde-navigation-market" + SUFFIX),
                            "session-init", checkpoint], check=True,
                           stdout=subprocess.DEVNULL, timeout=8)
            with native_server(server, checkpoint) as url:
                first = browser_run(browser, root / "first", url)
            before = checkpoint.read_bytes()
            with native_server(server, checkpoint) as url:
                replay = browser_run(browser, root / "replay", url + "?replay")
                if checkpoint.read_bytes() != before:
                    raise ValueError("native replay changed checkpoint bytes")
        if first["receipt"] != replay["receipt"] or replay["conflict"] != 409:
            raise ValueError("restart did not replay the original native receipt")
        if first["later"] != replay["before"] or replay["before"] != replay["after"]:
            raise ValueError("restart did not preserve the joined state")
        if (first["motionText"], first["payrollText"]) != (replay["motionText"], replay["payrollText"]):
            raise ValueError("movement or payroll DOM changed on replay")
    except (OSError, ValueError, KeyError, queue.Empty, subprocess.SubprocessError) as error:
        parser.exit(1, f"joined native HTTP browser acceptance failed: {error}\n")
    print(json.dumps({"first": first, "replay": replay}, sort_keys=True))


if __name__ == "__main__":
    main()
