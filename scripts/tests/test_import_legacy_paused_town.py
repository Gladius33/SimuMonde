"""A genuine archived administrative pause and an explicit native resume."""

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
class PausedTownImport(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.engine = Path(os.environ["SIMUMONDE_LEGACY_IMPORT_BIN"]).resolve()
        self.town = Path(os.environ["SIMUMONDE_REGIONAL_TOWN_BIN"]).resolve()
        with Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]).open("rb") as file:
            data = file.read(MAX_ARCHIVE + 1)
        self.assertLessEqual(len(data), MAX_ARCHIVE)
        self.assertEqual(hashlib.sha256(data).hexdigest(), PINNED_HASH)
        with zipfile.ZipFile(io.BytesIO(data)) as archive:
            for name in archive.namelist():
                match = re.fullmatch(r"SimuMonde-v0\.4\.126/((?:src|outils)/[a-z][a-z0-9-]*\.mjs)", name)
                if match:
                    target = self.root / match[1]
                    target.parent.mkdir(exist_ok=True)
                    target.write_bytes(archive.read(name))
        subprocess.run(
            ["node", "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {createSimulationBackend} from './outils/backend.mjs';
                const backend = await createSimulationBackend({
                    count: 4, seed: 7341, startClock: false, savePath: 'paused.json'
                });
                try {
                    const base = new URL(backend.url);
                    assert.equal(base.hostname, '127.0.0.1');
                    const world = backend.world();
                    world.time = 29099;
                    world.treasury = 120;
                    assert.equal(world.payrollFirm(3), 1);
                    assert.equal(world.payWage(3), 0);
                    world.businessCash[1] = 7;
                    const response = await fetch(new URL('/api/v1/command', base), {
                        method: 'POST', redirect: 'error', signal: AbortSignal.timeout(3000),
                        headers: {authorization: 'Bearer ' + backend.token,
                                  'content-type': 'application/json'},
                        body: JSON.stringify({type: 'pause'})
                    });
                    assert.equal(response.status, 200);
                    assert.equal((await response.json()).ok, true);
                    backend.step(2);
                    assert.equal(world.time, 29099);
                    assert.equal(world.tickCount, 0);
                    assert.equal(world.paused, true);
                    assert.equal((await backend.save()).mode, 'checkpoint');
                } finally {
                    await backend.close();
                }
            """],
            cwd=self.root, capture_output=True, timeout=15, check=True,
            env={key: value for key, value in os.environ.items()
                 if not key.upper().startswith("NODE_")},
        )
        self.source = self.root / "paused.json"

    def run_cli(self, *args):
        return subprocess.run(list(map(str, args)), capture_output=True,
                              timeout=10, check=False)

    def json_ok(self, *args):
        result = self.run_cli(*args)
        self.assertEqual(result.returncode, 0, result.stderr)
        return json.loads(result.stdout)

    def test_imported_pause_freezes_due_payroll_until_explicit_resume(self):
        original = self.source.read_bytes()
        historical = json.loads(original)
        self.assertIs(historical["paused"], True)
        self.assertEqual(historical["legacyWageArrears"], [[7, 3]])
        seed, fresh = (self.root / name for name in ("seed", "not-created"))
        self.json_ok(sys.executable, SCRIPT, self.source, "--engine", self.engine,
                     "--seed-regional-town", seed, "--known-layout", "v0.4.126-central",
                     "--fresh-local-counters")
        os.utime(seed, (1735689600, 1735689600))
        staged, timestamp = seed.read_bytes(), seed.stat().st_mtime_ns
        cli = (self.town, "--legacy-central", "4")
        before = self.json_ok(*cli, "status", seed)
        self.assertIs(before["paused"], True)
        self.assertEqual((before["tick"], before["sim_time_s"], before["regional_period"]),
                         (0, 29099, 28800))
        self.assertEqual(before["wages_paid"], [0, 0])
        self.assertEqual(self.json_ok(*cli, "set-paused", seed, "pause"), before)
        for args, reason in ((("advance", seed, 2), b"is paused"),
                             (("split", seed, fresh, 2), b"is paused"),
                             (("set-paused", seed, "toggle"), b"must be pause or resume")):
            with self.subTest(operation=args[0]):
                result = self.run_cli(*cli, *args)
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(result.stdout, b"")
                self.assertIn(reason, result.stderr)
                self.assertFalse(fresh.exists())
                self.assertEqual(seed.read_bytes(), staged)
                self.assertEqual(seed.stat().st_mtime_ns, timestamp)

        resumed = self.json_ok(*cli, "set-paused", seed, "resume")
        self.assertEqual(resumed, before | {"paused": False})
        self.assertEqual(self.json_ok(*cli, "status", seed), resumed)
        after_first = self.json_ok(*cli, "advance", seed, 1)
        self.assertEqual(after_first["sim_time_s"], 29099.5)
        self.assertEqual(after_first["wages_paid"], [0, 0])
        after_second = self.json_ok(*cli, "advance", seed, 1)
        self.assertEqual(after_second["sim_time_s"], 29100)
        self.assertEqual(after_second["effects"]["regional_commits"], 1)
        self.assertEqual(after_second["wages_paid"], [3, 0])
        self.assertEqual(after_second["wallets"], [102, 88, 35, 50])
        after_third = self.json_ok(*cli, "advance", seed, 1)
        self.assertEqual(after_third["effects"]["regional_commits"], 0)
        self.assertEqual(after_third["wages_paid"], after_second["wages_paid"])
        self.assertEqual(after_third["wallets"], after_second["wallets"])
        self.assertEqual(self.source.read_bytes(), original)


if __name__ == "__main__":
    unittest.main()
