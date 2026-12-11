"""Archived East geometry, with no imported accounting or domain logic."""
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


def pin(path):
    return digest(path.read_bytes())


def call(*args, **kwargs):
    return subprocess.run(list(map(str, args)), capture_output=True, timeout=30, **kwargs)


@unittest.skipUnless(sys.platform.startswith("linux") and ARCHIVE and NODE and all(BINS),
                     "archived producer and three real Linux executables required")
class NeutralEastCut(unittest.TestCase):
    def checked(self, *args):
        r = call(sys.executable, "-B", *args)
        self.assertEqual((r.returncode, r.stderr), (0, b""))
        return r.stdout, json.loads(r.stdout)

    def test_exact_archived_east_geometry_reopens_three_independent_neutral_members(self):
        arc = Path(ARCHIVE).resolve()
        nav, adm, rng = [Path(p).resolve() for p in BINS]
        self.assertEqual(pin(arc), "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            ref = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))["extract_reference"](arc, folder)
            made = call(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World} from './src/core.mjs';
                import {Occupancy} from './src/occupancy.mjs';
                const world = new World(3,73);
                assert.ok(world.activateEastMarket(20));
                const limit=world.occupancyPlaces().find(v=>v.id==='market-east');
                const inside=[limit.x+1,limit.y+1], outside=[limit.x-1,limit.y+1];
                assert.deepEqual(inside,[1801,781]);
                [world.x[0],world.y[0]]=inside;
                [world.x[1],world.y[1]]=outside;
                world.setRoadClosed(0,1,true);
                world._setDestination(1,...inside);
                world.setBuildingCapacity('market-east',1);
                const o=world._occupancy=new Occupancy(world.occupancyPlaces());
                o.moved(...outside,...inside);
                assert.equal(o.admit(1,...outside,...inside,world.time),false);
                const save=world.serialize();
                assert.deepEqual(World.deserialize(save).serialize().admissionWaiting,
                                 [['market-east',[[1,28800]]]]);
                await writeFile('east.json',JSON.stringify(save));
                world.rand();
                process.stdout.write(JSON.stringify({next:world.seed}));
            """, cwd=ref, env={k: v for k, v in os.environ.items() if not k.upper().startswith("NODE_")})
            self.assertEqual(made.returncode, 0, made.stderr)
            archived = json.loads(made.stdout)
            source = ref / "east.json"
            original = source.read_bytes()
            credentials = ("--navigation-bin", nav, "--navigation-sha256", pin(nav),
                           "--admission-bin", adm, "--admission-sha256", pin(adm), "--ttl-seconds", 0)
            review = (SCRIPTS / "review-neutral-world-cut.py", source,
                      "--source-sha256", pin(source), *credentials)
            refused = call(sys.executable, "-B", *review)
            self.assertEqual((refused.returncode, refused.stdout), (2, b""))
            east = (*review, "--known-layout", "v0.4.126-east")
            raw, proposed = self.checked(*east)
            self.assertEqual((proposed["layout"], proposed["navigation"]["geometry"],
                              proposed["admission"]["places"], proposed["population"]),
                             ("v0.4.126-east", "east", 6, 3))
            self.assertEqual(proposed["navigation"]["source"], proposed["admission"]["source"])
            cut = folder / "east.cut"
            self.checked(*east, "--publish", cut, "--expect-review-sha256", digest(raw))
            get = (SCRIPTS / "receive-neutral-world-cut.py", cut, "--bundle-sha256", pin(cut),
                   "--expect-review-sha256", digest(raw))
            n, a = folder / "nav", folder / "admission"
            for component, program, output in (("navigation", nav, n), ("admission", adm, a)):
                self.checked(*get, "--component", component, "--native-bin", program,
                             "--native-sha256", pin(program), "--publish", output)
            observed = call(nav, "status", n, check=True).stdout
            self.assertIn(b"scope\tlegacy-east-navigation-cut\n", observed)
            self.assertIn(b"wait\tmarket-east\t1\t28800\t28800\n", observed)
            self.assertIn(b"closed\t0\t1\n", observed)
            catalogue = json.loads(call(adm, "bundle-catalogue-json", a, check=True).stdout)
            active = {r["id"]: r["capacity"] for r in catalogue["places"]}
            self.assertEqual(len(active),7)
            self.assertEqual((active["market-east"], active["market"], active["park"]), (1,5700,None))
            overlay_tool = SCRIPTS / "extend-neutral-cut-rng.py"
            opts = (source, cut, "--source-sha256", pin(source), "--cut-sha256", pin(cut),
                    "--cut-review-sha256", digest(raw), "--scenario-sha256", pin(rng))
            reviewed, _ = self.checked(overlay_tool, "check", *opts)
            overlay, restored = folder / "overlay", folder / "rng"
            self.checked(overlay_tool, "publish", *opts, "--scenario-bin", rng,
                         "--expect-overlay-plan-sha256", digest(reviewed), overlay)
            self.checked(overlay_tool, "receive", overlay, "--overlay-sha256", pin(overlay),
                         "--expect-overlay-plan-sha256", digest(reviewed), "--component",
                         "rng-scenario", "--scenario-bin", rng, restored)
            call(rng, "advance-guarded", restored, "east-original-first-draw", 100, check=True)
            after = json.loads(call(rng, "status", restored, check=True).stdout)
            self.assertEqual((after["tick"], after["rng_state"]), (1, archived["next"]))
            self.assertEqual(source.read_bytes(), original)


if __name__ == "__main__":
    unittest.main()
