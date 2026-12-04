"""A pinned verified frozen pair projects only its materialized legacy game queue."""

import hashlib
import json
from pathlib import Path
import runpy
import shutil
import subprocess
import sys
import tempfile
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]
SCRIPT = SCRIPTS / "export-legacy-game-queue.py"
IMPORTER = SCRIPTS / "import-legacy-economy.py"
V1 = b"SM-LEGACY-GAME-QUEUE-V1\n"
V2 = b"SM-LEGACY-GAME-QUEUE-V2\n"


def invoke(*args):
    return subprocess.run([sys.executable, *args], capture_output=True, check=False, timeout=30)


def dump(value):
    return json.dumps(value, separators=(",", ":"), ensure_ascii=True).encode("ascii")


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def snapshot(*paths):
    return {path: (path.read_bytes(), path.stat().st_mtime_ns) for path in paths}


@unittest.skipUnless(shutil.which("node"), "Node is required for the existing verified pair decoder")
class GameQueuePair(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.source = self.root / "private-synthetic.json"
        self.journal = self.source.with_suffix(".json.journal")
        self.pins_path = self.root / "private-pins.json"
        tools = runpy.run_path(str(IMPORTER))
        columns = tools["CLASSIC_COLUMNS"] | tools["SOCIAL_COLUMNS"] | tools["ROUTE_COLUMNS"]
        self.initial_state = {
            "v": 3, "capacity": 3, "time": 28800, "tickCount": 7,
            "playerX": 0, "playerY": 0, "treasury": 0, "food": 0, "medicine": 0,
            "production": 0, "treated": 0, "farmYield": 1,
            "arrays": {name: [0] * (36 if name == "routeNodes" else 3) for name in sorted(columns)},
            "serviceWaiting": [[0, 28800]],
        }
        self.write_capture({"time": 28805.25, "tickCount": 8,
                            "serviceWaiting": [[4, 28800.25], [2, 28801]]})

    def write_capture(self, fields):
        self.source.write_bytes(dump(self.initial_state))
        self.base_pin = sha(self.source.read_bytes())
        delta = {"fields": fields, "arrays": {}}
        entry = {"seq": 1, "prev": self.base_pin, "delta": delta,
                 "hash": sha(dump([1, self.base_pin, delta]))}
        self.journal.write_bytes(dump(entry) + b"\n")
        audit = invoke(IMPORTER, self.source, "--audit-legacy-journal", "--legacy-journal",
                       self.journal, "--emit-audit-pins")
        self.assertEqual(audit.returncode, 0, audit.stderr or audit.stdout)
        self.pins = json.loads(audit.stdout)["pins"]
        self.pins_path.write_bytes(dump(self.pins))

    def export(self, *extra):
        return invoke(SCRIPT, self.source, "--legacy-journal", self.journal,
                      "--require-capture-pins", self.pins_path, *extra)

    def rejected(self, outcome):
        self.assertEqual(outcome.returncode, 2)
        self.assertEqual(outcome.stdout, b"")
        self.assertIn(b"game queue export refused", outcome.stderr)
        for secret in (self.source.name, self.journal.name, self.pins_path.name,
                       self.base_pin, *self.pins["sha256"].values()):
            self.assertNotIn(secret.encode(), outcome.stderr)

    def test_exact_pins_choose_materialized_waiting_rows_for_both_schemas(self):
        files = (self.source, self.journal, self.pins_path)
        before = snapshot(*files)
        for header, metadata, args in (
            (V1, b"3\t28805.25\t8\n", ()),
            (V2, b"3\t28805.25\t8\t2\n", ("--include-count",)),
        ):
            result = self.export(*args)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stderr, b"")
            self.assertEqual(result.stdout, header + metadata + b"1\t28801\n2\t28800.25\n")
        self.assertEqual(snapshot(*files), before)
        api = runpy.run_path(str(SCRIPT))["export_capture"]
        self.assertEqual(api(self.source, self.journal, self.pins_path, include_count=True),
                         V2 + b"3\t28805.25\t8\t2\n1\t28801\n2\t28800.25\n")

    def test_partial_mixed_malformed_and_stale_pins_emit_nothing(self):
        args = (SCRIPT, self.source)
        for extra in (
            (),
            ("--legacy-journal", self.journal),
            ("--require-capture-pins", self.pins_path),
            ("--legacy-journal", self.journal, "--require-base-sha256", self.base_pin),
            ("--legacy-journal", self.journal, "--require-capture-pins", self.pins_path,
             "--require-base-sha256", self.base_pin),
        ):
            self.rejected(invoke(*args, *extra))

        raw_pin = self.pins_path.read_bytes()
        self.pins_path.write_bytes(b"{}")
        self.rejected(self.export())
        self.pins_path.write_bytes(raw_pin)
        # Replays to the same materialized state, but no longer binds the exact pinned bytes.
        self.journal.write_bytes(b" " + self.journal.read_bytes())
        changed = snapshot(self.source, self.journal, self.pins_path)
        self.rejected(self.export("--include-count"))
        self.assertEqual(snapshot(*changed), changed)

    def test_a_valid_pair_pin_does_not_authorize_foreign_or_receipted_state(self):
        for fields in (
            {"serviceWaiting": [[1, 28800]]},
            {"commandReceipts": [["sensitive-command-001", "f" * 64, {"ok": True}]]},
        ):
            with self.subTest(field=next(iter(fields))):
                self.write_capture(fields)
                before = snapshot(self.source, self.journal, self.pins_path)
                self.rejected(self.export("--include-count"))
                self.assertEqual(snapshot(*before), before)
