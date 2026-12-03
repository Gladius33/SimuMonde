#!/usr/bin/env python3
"""Verify two native startup populations in sandboxed Chromium, before and after restart."""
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
    browser_run = runpy.run_path(str(SCRIPTS / "verify-native-navigation-browser.py"))["browser_run"]
    native_server = helpers["native_server"]
    server = bin_dir / ("simumonde-navigation-http" + helpers["SUFFIX"])
    cli = bin_dir / ("simumonde-mobility" + helpers["SUFFIX"])
    report = {}
    try:
        with tempfile.TemporaryDirectory(prefix="simumonde-native-population-browser-") as directory:
            root = Path(directory)
            for count in ("250", "1000"):
                checkpoint = root / (count + ".receipts")
                selector = ("--population", count)

                def command(name, *values):
                    subprocess.run([cli, name, checkpoint, *values, *selector],
                                   check=True, stdout=subprocess.DEVNULL, timeout=8)

                command("session-init")
                options = (*selector, "--population-acceptance-page")
                with native_server(server, checkpoint, *options) as url:
                    before = browser_run(browser, root / (count + "-before"),
                                         url + "/population-acceptance")
                command("session-advance", "browser-population-tick-01", "100")
                saved = checkpoint.read_bytes()
                with native_server(server, checkpoint, *options) as url:
                    after = browser_run(browser, root / (count + "-after"),
                                        url + "/population-acceptance")
                observation = {"population": count, "ids": "1–" + count}
                if before != dict(observation, tick="0") or after != dict(observation, tick="1"):
                    raise ValueError(f"{count}: unexpected population, IDs or tick after restart")
                if checkpoint.read_bytes() != saved:
                    raise ValueError(f"{count}: read-only fixture changed its checkpoint")
                report[count] = {"initial": before, "restarted": after}
    except (OSError, ValueError, KeyError, queue.Empty, subprocess.SubprocessError) as error:
        parser.exit(1, f"native population browser acceptance failed: {error}\n")
    print(json.dumps(report, sort_keys=True))


if __name__ == "__main__":
    main()
