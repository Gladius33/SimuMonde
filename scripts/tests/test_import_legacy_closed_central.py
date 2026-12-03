"""Archived administrative closure must gate native admission, food and freight."""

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
class ClosedCentralImport(unittest.TestCase):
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
                import {World} from './src/core.mjs';
                let world = new World(6, 7341);
                world.time = 29099;
                world.treasury = 120;
                world.food = 8;
                world.farmStock = 10;
                world.businessCash[3] = 50;
                world.x[1] = 829.5; world.y[1] = 900;
                world.goalX[1] = 846; world.goalY[1] = 900;
                world.x[2] = world.goalX[2] = 850;
                world.y[2] = world.goalY[2] = 900;
                world.hunger[1] = 85; world.hunger[2] = 90;
                world.activity[1] = world.activity[2] = 4;
                world.nextDecision[1] = world.nextDecision[2] = 32000;
                world.setPlayer(829.5, 900);
                assert.equal(world.jobs[5], 3);
                world.workSeconds[5] = 800;
                world.activity[5] = 1;
                assert(world.setBuildingCapacity('market', 1));
                world = World.deserialize(world.serialize());
                assert(!world._occupancy.admit(1, 829.5, 900, 831, 900, world.time));
                assert.deepEqual(world.serialize().admissionWaiting, [['market', [[1, 29099]]]]);
                assert(world.setBuildingCapacity('market', 0));
                const saved = world.serialize();
                assert.deepEqual(saved.admissionWaiting, []);
                assert.deepEqual(saved.legacyWageArrears, [[23, 2]]);
                assert.equal(saved.arrays.workSeconds[5], 0);
                process.stdout.write(JSON.stringify(saved));
            """],
            cwd=self.root, capture_output=True, timeout=10, check=True,
            env={key: value for key, value in os.environ.items()
                 if not key.upper().startswith("NODE_")},
        )
        self.closed = json.loads(probe.stdout)
        self.source = self.root / "closed.json"
        self.source.write_bytes(probe.stdout)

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

    def test_closed_market_preserves_capacity_and_old_debt_but_no_grants(self):
        seed, split, direct = (self.root / name for name in ("seed", "split", "direct"))
        archive_bytes = self.source.read_bytes()
        self.assertEqual(self.closed["capacityOverrides"], [["market", 0]])
        for destination in (seed, direct):
            seeded = self.json_ok(*self.import_options(self.source, "--seed-regional-town", destination))
            self.assertEqual(seeded["central_capacity"], 0)
        before = seed.read_bytes()
        self.assertEqual(before[12:20], b"SMRHHF02")  # reuse authoritative stored capacity
        cli = (self.town, "--legacy-central", "6")
        initial = self.json_ok(*cli, "status", seed)
        self.assertEqual(initial["positions"][2], [850, 900])  # occupancy was not evicted
        self.assertEqual(initial["wallets"][5], 101)
        wait = self.json_ok(*cli, "split", seed, split, 1)
        self.assertLess(wait["positions"][1][0], 830)
        after = self.json_ok(*cli, "advance", split, 1)
        self.assertEqual(after["sim_time_s"], 29100)
        self.assertEqual(after["effects"]["regional_commits"], 1)
        self.assertEqual(after["effects"]["served_ids"], [])
        self.assertEqual(after["central"], {"stock": 8, "cash": 48, "sales": 0})
        self.assertEqual(after["farm_stock"], 10)
        self.assertEqual(after["wallets"], [102, 88, 35, 47, 42, 103])
        self.assertEqual(after, self.json_ok(*cli, "advance", direct, 2))
        self.assertEqual(split.read_bytes(), direct.read_bytes())
        revisions = self.json_ok(*cli, "compare", seed, split)
        for side in ("left", "right"):
            self.assertEqual(revisions[side]["admission_requests"], 0)
            self.assertEqual(revisions[side]["food_requests"], 0)
        after_third = self.json_ok(*cli, "advance", split, 1)
        self.assertEqual(after_third["wallets"], after["wallets"])
        self.assertEqual(after_third["central"], after["central"])
        self.assertEqual(after_third["effects"]["regional_commits"], 0)
        self.assertEqual(seed.read_bytes(), before)
        self.assertEqual(self.source.read_bytes(), archive_bytes)

    def test_refuses_stale_queues_and_other_closure_semantics_without_writing(self):
        file = self.root / "bad.json"
        target = self.root / "never-created"
        for changes in ({"admissionWaiting": [["market", [[1, 29099]]]]},
                        {"serviceWaiting": [[5, 29099]]},
                        {"capacityOverrides": [["farm", 0]]},
                        {"centralSuspended": True},
                        {"liquidatingFirms": [3]}):
            with self.subTest(changes=changes):
                file.write_text(json.dumps(self.closed | changes), encoding="utf-8")
                diagnosis = self.cli(*self.import_options(file, "--check-regional-town"))
                self.assertEqual(diagnosis.returncode, 2)
                self.assertEqual(json.loads(diagnosis.stdout)["status"], "incompatible")
                result = self.cli(*self.import_options(file, "--seed-regional-town", target))
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(result.stdout, b"")
                self.assertFalse(target.exists())


if __name__ == "__main__":
    unittest.main()
