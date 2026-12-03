#!/usr/bin/env python3
"""Exercise native speed commands and their replay in sandboxed Chromium."""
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
        with tempfile.TemporaryDirectory(prefix="simumonde-native-speed-browser-") as directory:
            root = Path(directory)
            checkpoint = root / "demo.receipts"
            subprocess.run([bin_dir / ("simumonde-mobility" + SUFFIX),
                            "session-init", checkpoint], check=True,
                           stdout=subprocess.DEVNULL, timeout=8)
            with native_server(server, checkpoint, "--speed-acceptance-page") as url:
                first = browser_run(browser, root / "speed", url + "/speed-acceptance")
            saved = checkpoint.read_bytes()
            with native_server(server, checkpoint, "--speed-acceptance-page") as url:
                replay = browser_run(browser, root / "replay", url + "/speed-acceptance?replay")
            if checkpoint.read_bytes() != saved:
                raise ValueError("speed and step replays changed checkpoint bytes")
        if first["after"] != replay["before"] or replay["before"] != replay["after"]:
            raise ValueError("native speed or movement did not survive restart")
        if (first["receipt"], first["tick"]) != (replay["receipt"], replay["tick"]):
            raise ValueError("restart did not replay the original native receipts")
    except (OSError, ValueError, KeyError, queue.Empty, subprocess.SubprocessError) as error:
        parser.exit(1, f"native speed browser acceptance failed: {error}\n")
    print(json.dumps({"accelerated": first, "replayed": replay}, sort_keys=True))


if __name__ == "__main__":
    main()
