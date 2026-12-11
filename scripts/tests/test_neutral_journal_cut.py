"""A native joint cut and overlay bind the same immutable historical capture."""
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
BINS = [os.environ.get("SIMUMONDE_" + name) for name in
        ("HISTORICAL_NAVIGATION_BIN", "NEUTRAL_ADMISSION_MAP_BIN", "NEUTRAL_SCENARIO_BIN")]
NODE = shutil.which("node")


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def call(*args, **kwargs):
    return subprocess.run(list(map(str, args)), capture_output=True, timeout=30, **kwargs)


@unittest.skipUnless(sys.platform.startswith("linux") and ARCHIVE and NODE and all(BINS),
                     "archived producer and three real Linux executables required")
class NeutralJournalCut(unittest.TestCase):
    def checked(self, *args):
        r = call(sys.executable, "-B", *args)
        self.assertEqual((r.returncode, r.stderr), (0, b""))
        return r.stdout, json.loads(r.stdout)

    def test_native_neutral_cut_and_rng_refuse_a_bare_copy_of_the_same_journal_tip(self):
        arc = Path(ARCHIVE).resolve()
        nav, adm, rng = [Path(p).resolve() for p in BINS]
        self.assertEqual(digest(arc.read_bytes()),
                         "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            ref = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))["extract_reference"](arc, folder)
            made = call(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World} from './src/core.mjs';
                import {openPersistence} from './outils/persistence.mjs';
                import {lockSave} from './outils/save-lock.mjs';
                const world = new World(4,79);
                const base = 'capture.json', lease = await lockSave(base);
                try {
                    const disk = await openPersistence(base);
                    assert.equal((await disk.save(world.serialize())).mode,'checkpoint');
                    world.setPlayer(1040,940);
                    world.rand();
                    const target=world.serialize();
                    assert.equal((await disk.save(target)).mode,'delta');
                    await writeFile('exact-tip.json',JSON.stringify(target));
                    world.rand();
                    process.stdout.write(JSON.stringify({seed:target.seed,next:world.seed}));
                } finally { await lease.close(); }
            """, cwd=ref, env={k: v for k, v in os.environ.items() if not k.upper().startswith("NODE_")})
            self.assertEqual(made.returncode, 0, made.stderr)
            archived = json.loads(made.stdout)
            base = ref / "capture.json"
            journal = ref / "capture.json.journal"
            tip = ref / "exact-tip.json"
            frozen = {f: f.read_bytes() for f in (base, journal, tip)}
            _, audit = self.checked(SCRIPTS / "audit-legacy-capture.py", base,
                                    "--legacy-journal", journal, "--expect-materialized", tip,
                                    "--emit-audit-pins")
            pins = folder / "independent.pins"
            pins.write_text(json.dumps(audit["pins"]), encoding="ascii")
            source = (base, "--capture-pins", pins, "--legacy-journal", journal)
            cut_tool = SCRIPTS / "review-neutral-world-cut.py"
            native = ("--navigation-bin", nav, "--navigation-sha256", digest(nav.read_bytes()),
                      "--admission-bin", adm, "--admission-sha256", digest(adm.read_bytes()),
                      "--ttl-seconds", 0)
            raw, review = self.checked(cut_tool, *source, *native)
            self.assertEqual(review["navigation"]["source"], audit["pins"])
            self.assertEqual(review["admission"]["source"], audit["pins"])
            self.assertEqual(review["source_sha256"], digest(tip.read_bytes()))
            cut = folder / "native-cut"
            self.checked(cut_tool, *source, *native, "--publish", cut,
                         "--expect-review-sha256", digest(raw))
            overlay_tool = SCRIPTS / "extend-neutral-cut-rng.py"
            cut_args = (cut, "--cut-sha256", digest(cut.read_bytes()),
                        "--cut-review-sha256", digest(raw), "--scenario-sha256", digest(rng.read_bytes()))
            refused = call(sys.executable, "-B", overlay_tool, "check", tip,
                           "--source-sha256", digest(tip.read_bytes()), *cut_args)
            self.assertEqual((refused.returncode, refused.stdout), (2, b""))
            reviewed, planned = self.checked(overlay_tool, "check", *source, *cut_args)
            self.assertEqual(planned["seed_plan"]["projection"]["state"], archived["seed"])
            self.assertEqual(planned["seed_plan"]["projection"]["source"], audit["pins"])
            overlay = folder / "native-overlay"
            self.checked(overlay_tool, "publish", *source, *cut_args, "--scenario-bin", rng,
                         "--expect-overlay-plan-sha256", digest(reviewed), overlay)
            resumed = folder / "native-rng"
            self.checked(overlay_tool, "receive", overlay, "--overlay-sha256", digest(overlay.read_bytes()),
                         "--expect-overlay-plan-sha256", digest(reviewed), "--component", "rng-scenario",
                         "--scenario-bin", rng, resumed)
            advance = call(rng, "advance-guarded", resumed, "journal-overlay-first-draw", 100)
            self.assertEqual(advance.returncode, 0, advance.stderr)
            state = json.loads(call(rng, "status", resumed, check=True).stdout)
            self.assertEqual((state["tick"], state["rng_state"]), (1, archived["next"]))
            self.assertEqual({f: f.read_bytes() for f in frozen}, frozen)


if __name__ == "__main__":
    unittest.main()
