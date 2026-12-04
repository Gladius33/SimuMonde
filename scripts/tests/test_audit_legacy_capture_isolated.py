"""Old and independent capture tools agree, without including the economic importer."""
import hashlib
import json
from pathlib import Path
import runpy
import shutil
import subprocess
import sys
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
SCRIPTS = HERE.parent
NODE = shutil.which("node")


def dump(value):
    return json.dumps(value, separators=(",", ":"), ensure_ascii=True).encode("ascii")


def invoke(script, *args):
    return subprocess.run([sys.executable, script, *args], capture_output=True,
                          check=False, timeout=30)


class IsolatedLegacyCapture(unittest.TestCase):
    @unittest.skipUnless(NODE, "the archived journal decoder uses Node")
    def test_isolated_capture_audit_and_queue_export_match_existing_operator(self):
        support = runpy.run_path(str(HERE / "test_export_legacy_game_queue.py"))
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            kit = folder / "independent tools"
            kit.mkdir()
            for item in ("legacy-source-reader.py", "legacy-journal-pins.py",
                         "replay-legacy-v3-journal.mjs", "audit-legacy-capture.py",
                         "export-legacy-game-queue.py"):
                shutil.copyfile(SCRIPTS / item, kit / item)
            self.assertFalse((kit / "import-legacy-economy.py").exists())

            base, expected = folder / "frozen.json", folder / "materialized.json"
            journal = folder / "frozen.json.journal"
            start = support["fixture"]([[4, 20]])
            patch = {"time": 25.75, "tickCount": 18, "serviceWaiting": [[0, 25.25], [4, 20]]}
            delta = {"fields": patch, "arrays": {}}
            previous = hashlib.sha256(dump(start)).hexdigest()
            row = {"seq": 1, "prev": previous, "delta": delta,
                   "hash": hashlib.sha256(dump([1, previous, delta])).hexdigest()}
            base.write_bytes(dump(start))
            expected.write_bytes(dump(start | patch))
            journal.write_bytes(dump(row) + b"\n")
            opts = ("--legacy-journal", journal, "--expect-materialized", expected, "--emit-audit-pins")
            snapshots = {p: (p.read_bytes(), p.stat().st_mtime_ns) for p in (base, journal, expected)}
            old = invoke(SCRIPTS / "import-legacy-economy.py", base, "--audit-legacy-journal", *opts)
            new = invoke(kit / "audit-legacy-capture.py", base, *opts)
            self.assertEqual((old.returncode, new.returncode), (0, 0), old.stderr + new.stderr)
            self.assertEqual(new.stdout, old.stdout)
            self.assertTrue(json.loads(new.stdout)["expected_bytes_matched"])

            pins = folder / "trusted-cut.json"
            pins.write_bytes(dump(json.loads(new.stdout)["pins"]))
            exported = invoke(kit / "export-legacy-game-queue.py", base, "--legacy-journal", journal,
                              "--require-capture-pins", pins, "--include-count")
            self.assertEqual(exported.returncode, 0, exported.stderr)
            self.assertEqual(exported.stdout, b"SM-LEGACY-GAME-QUEUE-V2\n3\t25.75\t18\t2\n0\t25.25\n2\t20\n")
            classify = invoke(kit / "audit-legacy-capture.py", journal, "--classify-legacy-source")
            self.assertEqual(classify.returncode, 2, classify.stderr)
            self.assertEqual(json.loads(classify.stdout)["disposition"], "requires_base_and_verified_replay")
            conflicting = invoke(kit / "audit-legacy-capture.py", base, "--classify-legacy-source", *opts)
            self.assertEqual((conflicting.returncode, conflicting.stdout), (2, b""))
            self.assertNotIn(base.name.encode(), conflicting.stderr)
            self.assertEqual({p: (p.read_bytes(), p.stat().st_mtime_ns) for p in snapshots}, snapshots)
