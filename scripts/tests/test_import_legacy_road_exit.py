"""Archived closed-road journey and both forms of unsafe unfinished exit."""

import copy
import hashlib
import io
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import unittest
import zipfile

SCRIPT = Path(__file__).resolve().parents[1] / "import-legacy-economy.py"
PINNED_HASH = "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab"
MAX_ARCHIVE = 2 * 1024 * 1024


@unittest.skipUnless(
    all(os.environ.get(key) for key in ("SIMUMONDE_REFERENCE_ZIP",
                                       "SIMUMONDE_LEGACY_IMPORT_BIN",
                                       "SIMUMONDE_REGIONAL_TOWN_BIN")),
    "private pinned archive and actual native CLI binaries required",
)
class ClosedRoadExitImport(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.engine = Path(os.environ["SIMUMONDE_LEGACY_IMPORT_BIN"]).resolve()
        self.town = Path(os.environ["SIMUMONDE_REGIONAL_TOWN_BIN"]).resolve()
        with Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]).open("rb") as file:
            data = file.read(MAX_ARCHIVE + 1)
        self.assertLessEqual(len(data), MAX_ARCHIVE)
        self.assertEqual(hashlib.sha256(data).hexdigest(), PINNED_HASH)
        src = self.root / "src"
        src.mkdir()
        with zipfile.ZipFile(io.BytesIO(data)) as archive:
            for name in archive.namelist():
                match = re.fullmatch(r"SimuMonde-v0\.4\.126/src/([a-z][a-z-]+\.mjs)", name)
                if match:
                    (src / match[1]).write_bytes(archive.read(name))
        probe = subprocess.run(
            ["node", "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {World, ROAD_NODES, crossesClosedRoad} from './src/core.mjs';
                const world = new World(4, 7341);
                const traveller = 1;
                function start(world, x, y) {
                    world.x[traveller] = world.goalX[traveller] = x;
                    world.y[traveller] = world.goalY[traveller] = y;
                    world.setPlayer(x, y);
                    world.activity[traveller] = 4;
                    world.state[traveller] = 1;
                    world.nextDecision[traveller] = world.time + 1000;
                }
                start(world, 650, 880);
                assert(world.setRoadClosed(1, 6, true));
                world._setDestination(traveller, 950, 900);
                assert.equal(world.routeCount[traveller], 2);
                assert.equal(world.routeCursor[traveller], 0);
                assert.deepEqual(Array.from(world.routeNodes.slice(12, 14)), [6, 7]);
                assert(!crossesClosedRoad(...ROAD_NODES[7], 950, 900, 1, 6));
                assert(crossesClosedRoad(...ROAD_NODES[7], 650, 850, 1, 6));
                assert(crossesClosedRoad(650, 880, 950, 900, 1, 6));

                const short = new World(4, 7341);
                start(short, 699.5, 900);
                short._setDestination(traveller, 700.5, 900);
                assert.equal(short.routeCount[traveller], 0);
                assert(short.setRoadClosed(1, 6, true));
                assert.equal(short.routeCount[traveller], 0);
                assert(crossesClosedRoad(699.5, 900, 700.5, 900, 1, 6));
                process.stdout.write(JSON.stringify([world.serialize(), short.serialize()]));
            """],
            cwd=self.root, capture_output=True, timeout=10, check=True,
            env={key: value for key, value in os.environ.items()
                 if not key.upper().startswith("NODE_")},
        )
        self.detour, self.short = json.loads(probe.stdout)

    def cli(self, *args):
        return subprocess.run(list(map(str, args)), capture_output=True,
                              timeout=10, check=False)

    def json_ok(self, *args):
        result = self.cli(*args)
        self.assertEqual(result.returncode, 0, result.stderr)
        return json.loads(result.stdout)

    def import_options(self, source, *mode):
        return (sys.executable, SCRIPT, source, "--engine", self.engine, *mode,
                "--known-layout", "v0.4.126-central", "--fresh-local-counters")

    def snapshot(self, name, data):
        file = self.root / name
        file.write_text(json.dumps(data), encoding="utf-8")
        return file

    def seed(self, source, destination):
        return self.json_ok(*self.import_options(source, "--seed-regional-town", destination))

    def test_detour_restart_and_short_archived_closure_tolerance(self):
        source = self.snapshot("archived-detour.json", self.detour)
        archived_bytes = source.read_bytes()
        seed, split, direct = (self.root / name for name in ("seed", "split", "direct"))
        for output in (seed, direct):
            self.seed(source, output)
        original = seed.read_bytes()
        cli = (self.town, "--legacy-central", "4")
        first = self.json_ok(*cli, "status", seed)
        self.assertEqual(first["positions"][1], [650, 880])
        self.assertEqual(first["closed_roads"], [[1, 6]])
        partial = self.json_ok(*cli, "split", seed, split, 1)
        self.assertGreater(partial["positions"][1][1], 880)
        self.assertLess(partial["positions"][1][0], 700)
        continued = self.json_ok(*cli, "advance", split, 1)
        self.assertEqual(continued["closed_roads"], [[1, 6]])
        self.assertEqual(continued, self.json_ok(*cli, "advance", direct, 2))
        self.assertEqual(split.read_bytes(), direct.read_bytes())
        self.assertEqual(seed.read_bytes(), original)
        self.assertEqual(source.read_bytes(), archived_bytes)

        source = self.snapshot("near-terminal.json", self.short)
        target = self.root / "near-terminal"
        self.seed(source, target)
        status = self.json_ok(*cli, "status", target)
        self.assertEqual(status["closed_roads"], [[1, 6]])
        self.assertEqual(status["positions"][1], [699.5, 900])

    def test_active_exit_and_direct_final_leg_crossings_refuse_publication(self):
        source = self.snapshot("valid.json", self.detour)
        published = self.root / "published"
        self.seed(source, published)
        published_bytes = published.read_bytes()

        active_exit = copy.deepcopy(self.detour)
        active_exit["arrays"]["goalX"][1] = 650
        active_exit["arrays"]["goalY"][1] = 850
        final_leg = copy.deepcopy(self.detour)
        final_leg["arrays"]["routeCursor"][1] = final_leg["arrays"]["routeCount"][1]
        direct = copy.deepcopy(self.detour)
        direct["arrays"]["routeCount"][1] = 0

        for variant, reason in ((active_exit, "journey exit"), (final_leg, "journey final leg"),
                                (direct, "journey final leg")):
            with self.subTest(reason=reason):
                source = self.snapshot("invalid.json", variant)
                checked = self.cli(*self.import_options(source, "--check-regional-town"))
                self.assertEqual(checked.returncode, 2, checked.stderr)
                diagnosis = json.loads(checked.stdout)
                self.assertEqual(diagnosis["stage"], "native_validation")
                self.assertIn(reason, diagnosis["reason"])
                fresh = self.root / "never-created"
                for target in (fresh, published):
                    result = self.cli(*self.import_options(source, "--seed-regional-town", target))
                    self.assertNotEqual(result.returncode, 0)
                    self.assertEqual(result.stdout, b"")
                    self.assertIn(reason.encode(), result.stderr)
                self.assertFalse(fresh.exists())
                self.assertEqual(published.read_bytes(), published_bytes)


if __name__ == "__main__":
    unittest.main()
