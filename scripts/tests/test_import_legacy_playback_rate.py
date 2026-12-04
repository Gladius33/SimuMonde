"""Preserve an archived local backend speed command in the joined owner."""

import hashlib
import io
import json
import os
from pathlib import Path
import re
import runpy
import struct
import subprocess
import sys
import tempfile
import unittest
import zipfile

SCRIPT = Path(__file__).resolve().parents[1] / "import-legacy-economy.py"
PINNED_HASH = "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab"
MAX_ARCHIVE = 2 * 1024 * 1024


class PublicPlaybackSettings(unittest.TestCase):
    def test_defaults_are_independent_and_explicit_invalid_values_are_refused(self):
        parse = runpy.run_path(str(SCRIPT))["joined_playback_settings"]
        for source, expected in (
            ({}, (1, False)),
            ({"paused": True}, (1, True)),
            ({"speed": 8}, (8, False)),
            ({"speed": 0.25, "paused": True}, (0.25, True)),
        ):
            with self.subTest(source=source):
                actual = parse(source)
                self.assertEqual(actual[0], expected[0])
                self.assertIs(actual[1], expected[1])
        for source in (
            {"speed": None}, {"speed": True}, {"speed": "1"}, {"speed": 8.01},
            {"speed": float("nan")}, {"speed": float("inf")}, {"paused": 0},
            {"paused": "false"}, {"paused": None},
        ):
            with self.subTest(source=source), self.assertRaises(ValueError):
                parse(source)


@unittest.skipUnless(
    all(os.environ.get(key) for key in ("SIMUMONDE_REFERENCE_ZIP",
                                       "SIMUMONDE_LEGACY_IMPORT_BIN",
                                       "SIMUMONDE_REGIONAL_TOWN_BIN")),
    "private pinned archive and actual native CLI binaries required",
)
class PlaybackRateImport(unittest.TestCase):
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
                import {writeFile} from 'node:fs/promises';
                import {createSimulationBackend} from './outils/backend.mjs';
                const backend = await createSimulationBackend({
                    count: 4, seed: 7341, startClock: false, savePath: 'selected.json'
                });
                try {
                    const base = new URL(backend.url);
                    assert.equal(base.hostname, '127.0.0.1');
                    await writeFile('default.json', JSON.stringify(backend.world().serialize()));
                    const response = await fetch(new URL('/api/v1/command', base), {
                        method: 'POST', redirect: 'error', signal: AbortSignal.timeout(3000),
                        headers: {authorization: 'Bearer ' + backend.token,
                                  'content-type': 'application/json'},
                        body: JSON.stringify({type: 'speed', value: 2.75})
                    });
                    assert.equal(response.status, 200);
                    assert.equal((await response.json()).ok, true);
                    backend.step();
                    assert.equal(backend.world().tickCount, 1);
                    assert.equal(backend.world().time, 28803.3);
                    assert.equal((await backend.save()).mode, 'checkpoint');
                } finally {
                    await backend.close();
                }
            """],
            cwd=self.root, capture_output=True, timeout=15, check=True,
            env={key: value for key, value in os.environ.items()
                 if not key.upper().startswith("NODE_")},
        )
        self.source = self.root / "selected.json"

    def run_cli(self, *args):
        return subprocess.run(list(map(str, args)), capture_output=True,
                              timeout=10, check=False)

    def json_ok(self, *args):
        result = self.run_cli(*args)
        self.assertEqual(result.returncode, 0, result.stderr)
        return json.loads(result.stdout)

    def import_options(self, source, *mode):
        return (sys.executable, SCRIPT, source, "--engine", self.engine, *mode,
                "--known-layout", "v0.4.126-central", "--fresh-local-counters")

    def test_selected_rate_controls_native_clock_across_restart(self):
        historical = self.source.read_bytes()
        source = json.loads(historical)
        self.assertEqual(source["speed"], 2.75)
        self.assertEqual(source["time"], 28803.3)
        seed, split, direct, natural = (self.root / name for name in
                                        ("seed", "split", "direct", "default.seed"))
        for output in (seed, direct):
            self.json_ok(*self.import_options(self.source, "--seed-regional-town", output))
        self.json_ok(*self.import_options(self.root / "default.json", "--seed-regional-town", natural))
        self.assertEqual(seed.read_bytes()[12:20], b"SMRHHF03")
        self.assertEqual(natural.read_bytes()[12:20], b"SMRHHF02")

        cli = (self.town, "--legacy-central", "4")
        before = self.json_ok(*cli, "status", seed)
        self.assertEqual(before["playback_rate"], 2.75)
        self.assertEqual(struct.pack("<d", before["sim_time_s"]), struct.pack("<d", source["time"]))
        original = seed.read_bytes()
        pause = self.json_ok(*cli, "set-paused", seed, "pause")
        self.assertEqual(pause, before | {"paused": True})
        blocked = self.run_cli(*cli, "advance", seed, 2)
        self.assertNotEqual(blocked.returncode, 0)
        self.assertEqual(self.json_ok(*cli, "status", seed), pause)
        self.assertEqual(self.json_ok(*cli, "set-paused", seed, "resume"), before)
        self.assertEqual(seed.read_bytes(), original)
        part = self.json_ok(*cli, "split", seed, split, 1)
        self.assertEqual(part["playback_rate"], 2.75)
        self.assertEqual(part["sim_time_s"], source["time"] + 1.375)
        final = self.json_ok(*cli, "advance", split, 1)
        self.assertEqual(final["sim_time_s"], source["time"] + 2.75)
        self.assertEqual(final["playback_rate"], 2.75)
        self.assertEqual(final, self.json_ok(*cli, "advance", direct, 2))
        self.assertEqual(split.read_bytes(), direct.read_bytes())
        self.assertEqual(seed.read_bytes(), original)
        self.assertEqual(self.source.read_bytes(), historical)

    def test_archived_world_playback_defaults_are_independent(self):
        subprocess.run(
            ["node", "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World} from './src/core.mjs';
                const world = new World(25, 17);
                world.speed = 8;
                world.paused = true;
                const original = world.serialize();
                for (const [label, remove, speed, paused] of [
                    ['explicit', [], 8, true],
                    ['absent', ['speed', 'paused'], 1, false],
                    ['no-speed', ['speed'], 1, true],
                    ['no-pause', ['paused'], 8, false],
                ]) {
                    const state = {...original};
                    for (const key of remove) delete state[key];
                    const restored = World.deserialize(state);
                    assert.equal(restored.speed, speed);
                    assert.equal(restored.paused, paused);
                    await writeFile(label + '.json', JSON.stringify(state));
                }
            """],
            cwd=self.root, capture_output=True, timeout=15, check=True,
            env={key: value for key, value in os.environ.items()
                 if not key.upper().startswith("NODE_")},
        )
        for label, rate, paused, omitted in (
            ("explicit", 8, True, ()),
            ("absent", 1, False, ("speed", "paused")),
            ("no-speed", 1, True, ("speed",)),
            ("no-pause", 8, False, ("paused",)),
        ):
            with self.subTest(label=label):
                source = self.root / f"{label}.json"
                raw = source.read_bytes()
                document = json.loads(raw)
                self.assertEqual(document["v"], 3)
                for key in omitted:
                    self.assertNotIn(key, document)
                checkpoint = self.root / f"{label}.checkpoint"
                self.json_ok(*self.import_options(source, "--seed-regional-town", checkpoint))
                status = self.json_ok(self.town, "--legacy-central", "25", "status", checkpoint)
                self.assertEqual(status["playback_rate"], rate)
                self.assertIs(status["paused"], paused)
                self.assertEqual(status["sim_time_s"], document["time"])
                self.assertEqual(source.read_bytes(), raw)

    def test_present_invalid_pause_is_not_treated_as_absent(self):
        source = json.loads(self.source.read_bytes())
        file = self.root / "bad-pause.json"
        unused = self.root / "never-created-pause"
        for value in (None, 0, "false"):
            with self.subTest(value=value):
                file.write_text(json.dumps(source | {"paused": value}), encoding="utf-8")
                result = self.run_cli(*self.import_options(file, "--seed-regional-town", unused))
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(result.stdout, b"")
                self.assertIn(b"pause flag", result.stderr)
                self.assertFalse(unused.exists())

    def test_bad_legacy_rates_do_not_write_even_when_paused(self):
        source = json.loads(self.source.read_bytes())
        file = self.root / "bad.json"
        unused = self.root / "never-created"
        for rate in (0, 0.24, 8.01, True, "2.75", None):
            with self.subTest(rate=rate):
                file.write_text(json.dumps(source | {"speed": rate, "paused": True}), encoding="utf-8")
                result = self.run_cli(*self.import_options(file, "--seed-regional-town", unused))
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(result.stdout, b"")
                self.assertIn(b"playback speed", result.stderr)
                self.assertFalse(unused.exists())


if __name__ == "__main__":
    unittest.main()
