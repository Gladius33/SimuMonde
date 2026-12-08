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
