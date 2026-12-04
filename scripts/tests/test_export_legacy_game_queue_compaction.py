"""Game queue projection accepts only explicit, verified frozen compaction evidence."""

import hashlib
import json
import os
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
NODE = shutil.which("node")


def run(*args, cwd=None):
    return subprocess.run(args, cwd=cwd, capture_output=True, check=False, timeout=30)


class CompactionFlags(unittest.TestCase):
    def test_evidence_flags_require_paired_capture_and_predecessor_requires_intent(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            base = root / "private-base.json"
            base.write_bytes(b"{}")
            journal, pins, intent, predecessor = [
                root / name for name in ("private-base.json.journal", "private-pins.json",
                                         "private-base.json.compact", "private-predecessor.json")
            ]
            bare = ("--require-base-sha256", hashlib.sha256(base.read_bytes()).hexdigest())
            pair = ("--require-capture-pins", pins, "--legacy-journal", journal)
            for args in (
                bare + ("--legacy-compaction-intent", intent),
                bare + ("--legacy-compaction-predecessor", predecessor),
                pair + ("--legacy-compaction-predecessor", predecessor),
                ("--require-capture-pins", pins, "--legacy-compaction-intent", intent),
            ):
                out = run(sys.executable, SCRIPT, base, *args)
                self.assertEqual(out.returncode, 2)
                self.assertEqual(out.stdout, b"")
                self.assertEqual(out.stderr, b"game queue export refused: invalid arguments\n")
            self.assertEqual(set(root.iterdir()), {base})


@unittest.skipUnless(
    NODE and shutil.which("flock") and os.environ.get("SIMUMONDE_REFERENCE_ZIP"),
    "private reference, Node, and actual archived advisory-lock support required",
)
class ArchivedCompactionProjection(unittest.TestCase):
    def test_intent_synced_uses_pinned_materialization_not_published_predecessor(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            support = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))
            ref = support["extract_reference"](Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), root)
            base = root / "archive-base.json"
            generated = run(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {World} from './src/core.mjs';
                import {openPersistence} from './outils/persistence.mjs';
                import {lockSave} from './outils/save-lock.mjs';
                const base=process.argv[1];
                const lease=await lockSave(base);
                try {
                    const disk=await openPersistence(base,{compactAfter:1,onPhase: phase => {
                        if(phase==='intent-synced') throw Error('intent checkpoint cut');
                    }});
                    const world=new World(3,91);
                    world.serviceWaiting=new Map([[0,28800]]);
                    assert.equal((await disk.save(world.serialize())).mode,'checkpoint');
                    world.time=28805.25;
                    world.tickCount=2;
                    world.serviceWaiting=new Map([[4,28800.25]]);
                    await assert.rejects(disk.save(world.serialize()),/intent checkpoint cut/);
                } finally {
                    await lease.close();
                }
            """, base, cwd=ref)
            self.assertEqual(generated.returncode, 0, generated.stderr)
            journal = base.with_suffix(".json.journal")
            intent = base.with_suffix(".json.compact")
            lease_marker = base.with_suffix(".json.lock")
            pins = root / "private-pins.json"
            options = ("--legacy-journal", journal, "--legacy-compaction-intent", intent)
            audit = run(sys.executable, IMPORTER, base, "--audit-legacy-journal",
                        "--emit-audit-pins", *options)
            self.assertEqual(audit.returncode, 0, audit.stderr or audit.stdout)
            proof = json.loads(audit.stdout)["pins"]
            self.assertEqual(proof["evidence"], "verified_predecessor_materialization")
            pins.write_text(json.dumps(proof), encoding="utf-8")
            selected = (base, journal, intent, lease_marker, pins)
            snapshot = lambda: {path: (path.read_bytes(), path.stat().st_mtime_ns) for path in selected}
            before = snapshot()

            flags = ("--include-count", "--require-capture-pins", pins)
            accepted = run(sys.executable, SCRIPT, base, *flags, *options)
            self.assertEqual(accepted.returncode, 0, accepted.stderr or accepted.stdout)
            self.assertEqual(accepted.stderr, b"")
            self.assertEqual(accepted.stdout,
                             b"SM-LEGACY-GAME-QUEUE-V2\n3\t28805.25\t2\t1\n2\t28800.25\n")
            direct = runpy.run_path(str(SCRIPT))["export_capture"](
                base, journal, pins, include_count=True, compaction=intent,
            )
            self.assertEqual(direct, accepted.stdout)
            omitted = run(sys.executable, SCRIPT, base, *flags, "--legacy-journal", journal)
            self.assertEqual(omitted.returncode, 2)
            self.assertEqual(omitted.stdout, b"")
            self.assertNotIn(intent.name.encode(), omitted.stderr)
            self.assertNotIn(proof["sha256"]["intent"].encode(), omitted.stderr)
            self.assertEqual(snapshot(), before)
