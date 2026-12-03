"""Archived employment release, original debtor ownership and native restart."""

import hashlib
import importlib.util
import io
import json
import os
from pathlib import Path
import re
import struct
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
class ReleasedRosterImport(unittest.TestCase):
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
                const world = new World(4, 7341);
                world.time = 29099;
                world.treasury = 120; // no extra emergency salary funding
                assert.equal(world.payrollFirm(3), 1);
                assert.equal(world.payWage(3), 0);
                assert(world.assignEmployment(3, 0));
                world.businessCash[1] = 7; // enough for Farm's existing claim
                const released = world.serialize();
                assert(world.assignEmployment(3, 2)); // true historic active-role change
                process.stdout.write(JSON.stringify([released, world.serialize()]));
            """],
            cwd=self.root, capture_output=True, timeout=10, check=True,
            env={key: value for key, value in os.environ.items()
                 if not key.upper().startswith("NODE_")},
        )
        self.released, self.reassigned = json.loads(probe.stdout)

    def cli(self, *args, wire=None):
        return subprocess.run(list(map(str, args)), input=wire, capture_output=True,
                              timeout=10, check=False)

    def json_ok(self, *args):
        result = self.cli(*args)
        self.assertEqual(result.returncode, 0, result.stderr)
        return json.loads(result.stdout)

    def import_options(self, source, *mode):
        return (sys.executable, SCRIPT, source, "--engine", self.engine, *mode,
                "--known-layout", "v0.4.126-central", "--fresh-local-counters")

    def test_former_farm_debtor_survives_release_and_restart(self):
        source, seed, split, direct = (self.root / name for name in ("source", "seed", "split", "direct"))
        self.assertEqual(self.released["arrays"]["jobs"], [2, 0, 0, 0])
        self.assertEqual(self.released["arrays"]["employer"], [2, 0, 0, 0])
        self.assertEqual(self.released["legacyWageArrears"], [[7, 3]])
        source.write_text(json.dumps(self.released), encoding="utf-8")
        original = source.read_bytes()
        check = self.json_ok(*self.import_options(source, "--check-regional-town"))
        self.assertEqual(check["status"], "compatible")
        for destination in (seed, direct):
            self.json_ok(*self.import_options(source, "--seed-regional-town", destination))
        seed_bytes = seed.read_bytes()
        cli = (self.town, "--legacy-central", "4")
        before = self.json_ok(*cli, "status", seed)
        self.assertEqual(before["wallets"][3], 47)
        self.assertEqual(before["wages_paid"], [0, 0])
        part = self.json_ok(*cli, "split", seed, split, 1)
        self.assertEqual(part["effects"]["regional_commits"], 0)
        after = self.json_ok(*cli, "advance", split, 1)
        self.assertEqual(after["sim_time_s"], 29100)
        self.assertEqual(after["wallets"], [102, 88, 35, 50])
        self.assertEqual(after["wages_paid"], [3, 0])
        self.assertEqual(after["effects"]["regional_commits"], 1)
        self.assertEqual(after, self.json_ok(*cli, "advance", direct, 2))
        self.assertEqual(split.read_bytes(), direct.read_bytes())
        again = self.json_ok(*cli, "advance", split, 1)
        self.assertEqual(again["wallets"], after["wallets"])
        self.assertEqual(again["wages_paid"], after["wages_paid"])
        self.assertEqual(seed.read_bytes(), seed_bytes)
        self.assertEqual(source.read_bytes(), original)

    def test_active_reassignment_and_fiscal_roster_disagreement_never_write(self):
        source, target = (self.root / name for name in ("active.json", "never-created"))
        self.assertEqual(self.reassigned["arrays"]["jobs"][3], 2)
        source.write_text(json.dumps(self.reassigned), encoding="utf-8")
        result = self.cli(*self.import_options(source, "--seed-regional-town", target))
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(b"Resident(3)", result.stderr)
        self.assertEqual(result.stdout, b"")
        self.assertFalse(target.exists())

        spec = importlib.util.spec_from_file_location("legacy_import", SCRIPT)
        frontend = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(frontend)
        wire = frontend.joined_frame(self.released, frontend.projection(self.released))
        self.assertEqual(wire[:8], b"SMEV3T03")
        # A default active Farm role is independently valid in a resident row,
        # but cannot contradict the nested authoritative fiscal roster.
        rows = (12 + struct.unpack_from("<I", wire, 8)[0] + struct.calcsize("<QQIddBBQQ")
                + 12 + 2)
        job = rows + 3 * struct.calcsize("<I9f2d9B12B") + struct.calcsize("<I9f2d")
        self.assertEqual(wire[job], 0)
        wire[job] = 1
        result = self.cli(self.engine, "seed-regional-town", target, wire=wire)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(b"regional and resident projections disagree", result.stderr)
        self.assertEqual(result.stdout, b"")
        self.assertFalse(target.exists())


if __name__ == "__main__":
    unittest.main()
