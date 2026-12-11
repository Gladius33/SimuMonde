"""Pinned v3 compaction recovery, compared to archive and native Rust draws."""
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
ARCHIVE = os.environ.get("SIMUMONDE_REFERENCE_ZIP")
SCENARIO = os.environ.get("SIMUMONDE_NEUTRAL_SCENARIO_BIN")
NODE = shutil.which("node")


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def call(*args, **kwargs):
    return subprocess.run(list(map(str, args)), capture_output=True, timeout=30, **kwargs)


@unittest.skipUnless(sys.platform.startswith("linux") and ARCHIVE and SCENARIO and NODE,
                     "exact archive and native Linux operator required")
class ArchivedCompactionRng(unittest.TestCase):
    def test_compaction_rng_matches_four_archive_draws_and_refuses_substitution(self):
        arc, native = Path(ARCHIVE).resolve(), Path(SCENARIO).resolve()
        self.assertEqual(digest(arc.read_bytes()),
                         "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            ref = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))["extract_reference"](arc, folder)
            made = call(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {copyFile} from 'node:fs/promises';
                import {World} from './src/core.mjs';
                import {openPersistence} from './outils/persistence.mjs';
                import {lockSave} from './outils/save-lock.mjs';
                const world=new World(4,7341), before=world.serialize();
                world.setPlayer(1040,940);
                world.rand();
                const after=world.serialize();
                assert.notEqual(before.seed,after.seed);
                for(const phase of ['intent-synced','checkpoint-synced']) {
                    const base=phase+'.json', lease=await lockSave(base);
                    try {
                        const store=await openPersistence(base,{compactAfter:1,onPhase:mark=>{
                            if(mark===phase) throw Error('deliberate interruption');
                        }});
                        assert.equal((await store.save(before)).mode,'checkpoint');
                        if(phase==='checkpoint-synced') await copyFile(base,'predecessor.json');
                        await assert.rejects(store.save(after),/deliberate interruption/);
                    } finally { await lease.close(); }
                }
                const seed=after.seed, draws=[];
                for(let i=0;i<4;i++){world.rand();draws.push(world.seed);}
                process.stdout.write(JSON.stringify({seed,draws}));
            """, cwd=ref, env={k: v for k, v in os.environ.items()
                               if not k.upper().startswith("NODE_")})
            self.assertEqual(made.returncode, 0, made.stderr)
            archived = json.loads(made.stdout)
            p = folder / "next.plan"
            p.write_bytes(b"draw 0 4294967295\n")
            capture = []
            pinned = []
            for phase in ("intent-synced", "checkpoint-synced"):
                base = ref / (phase + ".json")
                journal, intent = (base.with_name(base.name + suffix) for suffix in (".journal", ".compact"))
                paths = [base, journal, intent, base.with_name(base.name + ".lock")]
                audit = ["--legacy-journal", journal, "--legacy-compaction-intent", intent]
                read = ["--journal", journal, "--legacy-compaction-intent", intent]
                if phase == "checkpoint-synced":
                    predecessor = ref / "predecessor.json"
                    paths.append(predecessor)
                    audit.extend(("--legacy-compaction-predecessor", predecessor))
                    read.extend(("--legacy-compaction-predecessor", predecessor))
                frozen = {f: f.read_bytes() for f in paths}
                confirmed = call(sys.executable, "-B", SCRIPTS / "audit-legacy-capture.py",
                                 base, *audit, "--emit-audit-pins")
                self.assertEqual(confirmed.returncode, 0, confirmed.stderr)
                pin = folder / f"{phase}.pins"
                pin.write_text(json.dumps(json.loads(confirmed.stdout)["pins"]), encoding="ascii")
                args = [sys.executable, "-B", SCRIPTS / "seed-scenario-from-legacy-rng.py",
                        base, *read, "--capture-pins", pin, "--plan", p,
                        "--plan-sha256", digest(p.read_bytes()), "--tick-ms", "25"]
                report = call(*args)
                self.assertEqual(report.returncode, 0, report.stderr)
                projection = json.loads(report.stdout)["projection"]
                self.assertEqual(projection["state"], archived["seed"])
                self.assertEqual(projection["source"], json.loads(pin.read_bytes()))
                out = folder / (phase + ".native")
                op = [*args, "--native", native, "--native-sha256", digest(native.read_bytes())]
                if capture:
                    wrong = call(*op, "--destination", out, "--reviewed-seed-plan-sha256", capture[0])
                    self.assertEqual((wrong.returncode, wrong.stdout), (2, b""))
                    self.assertFalse(out.exists())
                    swapped = args.copy()
                    swapped[swapped.index("--capture-pins") + 1] = pinned[0]
                    rejected = call(*swapped)
                    self.assertEqual((rejected.returncode, rejected.stdout), (2, b""))
                approved = digest(report.stdout)
                applied = call(*op, "--destination", out, "--reviewed-seed-plan-sha256", approved)
                self.assertEqual(applied.returncode, 0, applied.stderr)
                for i, expected in enumerate(archived["draws"], 1):
                    advance = call(native, "advance-guarded", out, f"legacy-compaction-rng-{i:02}", 25)
                    self.assertEqual(advance.returncode, 0, advance.stderr)
                    reopened = call(native, "status", out)
                    self.assertEqual(reopened.returncode, 0, reopened.stderr)
                    status = json.loads(reopened.stdout)
                    self.assertEqual((status["tick"], status["rng_state"]), (i, expected))
                self.assertEqual({f: f.read_bytes() for f in paths}, frozen)
                capture.append(approved)
                pinned.append(pin)
            self.assertNotEqual(*capture)


if __name__ == "__main__":
    unittest.main()
