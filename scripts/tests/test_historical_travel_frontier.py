"""A later-looking travel sample cannot rewind a continuously observed resident."""
import json
import os
from pathlib import Path
import runpy
import sys
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
TOOLS = runpy.run_path(str(HERE / "test_migrate_pinned_legacy_navigation.py"))
NODE, invoke, project, pin = (TOOLS[k] for k in ("NODE", "invoke", "project", "pin"))
ARCHIVE = os.environ.get("SIMUMONDE_REFERENCE_ZIP")
BINARY = os.environ.get("SIMUMONDE_HISTORICAL_NAVIGATION_BIN")


@unittest.skipUnless(sys.platform.startswith("linux") and NODE and ARCHIVE and BINARY,
                     "pinned historical archive and standalone native navigation required")
class HistoricalTravelFrontier(unittest.TestCase):
    def test_refuses_a_rewound_resident_in_later_exact_archive_frames(self):
        arc, binary = Path(ARCHIVE).resolve(), Path(BINARY).resolve()
        self.assertEqual(pin(arc), "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            ref = runpy.run_path(str(HERE.parent / "verify-reference-browser.py"))["extract_reference"](arc, folder)
            made = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World} from './src/core.mjs';
                import {NavigationObserver} from './outils/navigation-observer.mjs';
                const world = new World(2, 93);
                world.hunger.fill(90); world.activity.fill(4); world.state.fill(0);
                world.x.fill(700); world.y.fill(0);
                for (let i=0; i<2; ++i) world._setDestination(i, 1600, 1030);
                assert.ok(world.routeCount.every(n => n > 0 && n < 255));
                const observer = new NavigationObserver();
                for (const [name, dt] of [['first',0], ['second',240], ['third',480]]) {
                    world.time = 28800 + dt;
                    world.lastUpdate.fill(world.time);
                    await writeFile(name+'.json', JSON.stringify(world.serialize()));
                    observer.sample(world);
                }
                world.lastUpdate[1] = 28800;
                await writeFile('rewound.json', JSON.stringify(world.serialize()));
                const summary = observer.summary();
                assert.equal(summary.unchangedWithUpdate,4);
                process.stdout.write(JSON.stringify(summary));
            """, cwd=ref)
            self.assertEqual((made.returncode, made.stderr), (0, b""))
            expected = json.loads(made.stdout)
            snapshots = {}
            for name in ("first", "second", "third", "rewound"):
                original = ref / (name + ".json")
                native = folder / (name + ".bin")
                built = project(original, "--publish", native,
                                "--native-bin", binary, "--native-sha256", pin(binary))
                self.assertEqual((built.returncode, built.stderr), (0, b""))
                for item in (original, native):
                    snapshots[item] = (pin(item), item.stat().st_mtime_ns)

            def run(names):
                rows = "".join(name + ".bin\t1,2\n" for name in names)
                return invoke(binary, "observe-travel", "base", cwd=folder, input=rows.encode("ascii"))

            good = run(("first", "second", "third"))
            self.assertEqual((good.returncode, good.stderr), (0, b""))
            observed = json.loads(good.stdout)
            self.assertEqual(observed.pop("scope"), "neutral-historical-travel-observation-v1")
            self.assertEqual(observed.pop("frames"), 3)
            self.assertEqual(observed, expected)
            denied = run(("first", "second", "rewound"))
            self.assertEqual((denied.returncode, denied.stdout), (1, b""))
            self.assertIn(b"RegressedResidentUpdate", denied.stderr)
            self.assertNotIn(b"rewound.bin", denied.stderr)
            self.assertEqual(run(("first", "second", "third")).stdout, good.stdout)
            self.assertEqual({item: (pin(item), item.stat().st_mtime_ns) for item in snapshots}, snapshots)
