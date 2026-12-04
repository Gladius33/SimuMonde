"""Private content pins accept only complete and exactly typed evidence."""

import contextlib
import io
import json
from pathlib import Path
import runpy
import unittest

TOOLS = runpy.run_path(str(Path(__file__).resolve().parents[1] / "legacy-journal-pins.py"))
match = TOOLS["match_pins"]
SCHEMA = TOOLS["SCHEMA"]
PAIR = "verified_frozen_pair"
PREDECESSOR = "verified_predecessor_materialization"
SUCCESSOR = "verified_published_successor"


def pin(mode, records):
    hashes = {"base": "a" * 64, "journal": "b" * 64, "materialized": "c" * 64}
    if mode != PAIR:
        hashes["intent"] = "d" * 64
    if mode == SUCCESSOR:
        hashes["predecessor"] = "e" * 64
    return {"schema": SCHEMA, "evidence": mode, "records": records, "sha256": hashes}


def encode(record):
    return json.dumps(record).encode("utf-8")


class MatchPins(unittest.TestCase):
    def test_exact_pins_for_all_modes_and_record_bounds(self):
        for mode, counts in ((PAIR, (0, 63)), (PREDECESSOR, (1, 64)), (SUCCESSOR, (1, 64))):
            for count in counts:
                with self.subTest(mode=mode, count=count):
                    actual = pin(mode, count)
                    self.assertTrue(match(encode(actual), actual))
                    changed = pin(mode, count)
                    changed["sha256"]["journal"] = "f" * 64
                    self.assertFalse(match(encode(changed), actual))

    def test_strict_schema_types_labels_and_silent_refusal(self):
        output = io.StringIO()
        actual = pin(PAIR, 1)
        raw = encode(actual)
        with contextlib.redirect_stdout(output), contextlib.redirect_stderr(output):
            for bad in (
                raw.replace(b'"records": 1', b'"records": true'),
                raw.replace(b'"records": 1', b'"records": 1.0'),
                raw.replace(b'"records": 1', b'"records": 1, "records": 1'),
                raw.replace(b'"base": ', b'"base": 3, "base": '),
                raw.replace(b'"a' + b"a" * 63, b'"A' + b"a" * 63),
                raw + b"{}",
                raw + b"\xff",
                b" " * TOOLS["MAX_PIN_BYTES"] + raw,
                b"",
            ):
                self.assertFalse(match(bad, actual))
            for bad_actual in (
                pin(PAIR, True), pin(PAIR, 1.0), pin(PAIR, 64), pin(SUCCESSOR, 0),
                actual | {"path": "hidden"},
                actual | {"sha256": actual["sha256"] | {"intent": "d" * 64}},
                pin(SUCCESSOR, 1) | {"sha256": pin(PREDECESSOR, 1)["sha256"]},
            ):
                self.assertFalse(match(encode(bad_actual), bad_actual))
            self.assertFalse(match(raw, actual | {"records": True}))
        self.assertEqual(output.getvalue(), "")
