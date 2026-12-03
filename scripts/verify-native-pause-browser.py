#!/usr/bin/env python3
"""Exercise authoritative navigation pause and resume in sandboxed Chromium."""
import argparse
import json
from pathlib import Path
import queue
import runpy
import subprocess
import tempfile

SCRIPTS = Path(__file__).resolve().parent


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--browser", required=True, type=Path)
    parser.add_argument("--bin-dir", required=True, type=Path)
    args = parser.parse_args()
    browser = args.browser.resolve()
    bin_dir = args.bin_dir.resolve()
    helpers = runpy.run_path(str(SCRIPTS / "verify-native-road-browser.py"))
    native_server = helpers["native_server"]
    SUFFIX = helpers["SUFFIX"]
    server = bin_dir / ("simumonde-navigation-http" + SUFFIX)
    browser_run = runpy.run_path(str(SCRIPTS / "verify-native-navigation-browser.py"))["browser_run"]
    try:
        with tempfile.TemporaryDirectory(prefix="simumonde-native-pause-browser-") as directory:
            root = Path(directory)
            checkpoint = root / "demo.receipts"
            subprocess.run([bin_dir / ("simumonde-mobility" + SUFFIX),
                            "session-init", checkpoint], check=True,
                           stdout=subprocess.DEVNULL, timeout=8)
            for command, key, value in (("session-speed", "browser-setup-speed-01", "2"),
                                        ("session-advance", "browser-setup-debt-01", "650")):
                subprocess.run([bin_dir / ("simumonde-mobility" + SUFFIX),
                                command, checkpoint, key, value], check=True,
                               stdout=subprocess.DEVNULL, timeout=8)
            with native_server(server, checkpoint, "--pause-acceptance-page") as url:
                first = browser_run(browser, root / "pause", url + "/pause-acceptance")
            with native_server(server, checkpoint, "--pause-acceptance-page") as url:
                resumed = browser_run(browser, root / "resume", url + "/pause-acceptance?resume")
        if first["after"] != resumed["before"] or first["frozenReceipt"] != resumed["frozenReceipt"]:
            raise ValueError("restart did not preserve the paused state and frozen advance receipt")
    except (OSError, ValueError, KeyError, queue.Empty, subprocess.SubprocessError) as error:
        parser.exit(1, f"native pause browser acceptance failed: {error}\n")
    print(json.dumps({"paused": first, "resumed": resumed}, sort_keys=True))


if __name__ == "__main__":
    main()
