#!/usr/bin/env python3
"""Check only the three original v0.4.126 compaction SIGKILL tests."""

import argparse
import json
import os
from pathlib import Path
import re
import runpy
import subprocess
import tempfile

CASES = {202: "intent-synced", 203: "checkpoint-synced", 204: "journal-cleared"}
NAMES = [f"SIGKILL persistance : {phase}" for phase in CASES.values()]
BOUND = 16384
HERE = Path(__file__).resolve().parent


def parse_tap(raw):
    """Require each exact historical test plus a strict complete success summary."""
    if not 0 < len(raw) <= BOUND:
        raise ValueError("archived TAP is empty or outside its bound")
    lines = raw.decode("utf-8").splitlines()
    if not lines or lines[0] != "TAP version 13":
        raise ValueError("expected TAP version 13")
    verdicts = [x for x in lines if x.startswith(("ok ", "not ok ", "Bail out!"))]
    if verdicts != [f"ok {i} - {name}" for i, name in enumerate(NAMES, 1)]:
        raise ValueError("the exact original compaction tests did not all pass")
    observations = {
        r"[0-9]+\.\.[0-9]+": "1..3",
        r"# tests .*": "# tests 3",
        r"# pass .*": "# pass 3",
        r"# fail .*": "# fail 0",
        r"# cancelled .*": "# cancelled 0",
        r"# skipped .*": "# skipped 0",
        r"# todo .*": "# todo 0",
    }
    for pattern, expected in observations.items():
        if [x for x in lines if re.fullmatch(pattern, x)] != [expected]:
            raise ValueError("archived TAP summary is missing or inconsistent")
    return dict(CASES)


def verify(archive):
    if os.name == "nt":
        raise ValueError("the selected original SIGKILL tests require a Unix runner")
    reference = runpy.run_path(str(HERE / "verify-reference-browser.py"))
    env = {k:v for k,v in os.environ.items() if not k.upper().startswith("NODE_")}
    with tempfile.TemporaryDirectory(prefix="simumonde-historical-crash-") as work:
        try:
            source = reference["extract_reference"](archive, Path(work))
        except reference["VerificationError"] as error:
            raise ValueError("archive does not match the retained reference") from error
        version = subprocess.run(["node", "--version"], env=env, cwd=source, timeout=5,
                                 check=True, capture_output=True).stdout.decode("ascii").strip()
        if not re.fullmatch(r"v24\.[0-9]+\.[0-9]+", version):
            raise ValueError("use Node.js 24 for the historical crash reference")
        pattern = "^SIGKILL persistance : (" + "|".join(CASES.values()) + ")$"
        run = subprocess.run(
            ["node", "--test", "--test-reporter=tap", f"--test-name-pattern={pattern}",
             "tests/persistence-crash.test.mjs"],
            env=env, cwd=source, timeout=50, capture_output=True, check=True,
        )
        if run.stderr:
            raise ValueError("unexpected historical test stderr")
        passed = parse_tap(run.stdout)
    return {
        "schema": "simumonde-original-crash-reference-v1",
        "archive_sha256": reference["ARCHIVE_SHA256"],
        "node_version": version,
        "passed_original_reference_cases": passed,
        "native_equivalence_tested": False,
        "world_state_migrated": False,
        "release_authorized": False,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    args = parser.parse_args()
    try:
        result = verify(args.archive)
    except (OSError, RuntimeError, ValueError, subprocess.SubprocessError):
        parser.exit(2, "cannot verify the exact historical crash reference\n")
    print(json.dumps(result, sort_keys=True, separators=(",", ":")))


if __name__ == "__main__":
    main()
