"""Actual archived-serializer acceptance for the joined subsecond clock."""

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
MOTION_TIME = struct.Struct("<d")


class FractionalClockValidation(unittest.TestCase):
    def test_numeric_input_matches_receiving_range(self):
        spec = importlib.util.spec_from_file_location("legacy_import", SCRIPT)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        for value in (float("inf"), float("nan"), -0.5, 1 << 60, True, "28801.2"):
            with self.subTest(value=value), self.assertRaises(ValueError):
                module.joined_saved_time({"time": value})
        self.assertEqual(MOTION_TIME.pack(module.joined_saved_time({"time": 28801.2})),
                         MOTION_TIME.pack(28801.2))


@unittest.skipUnless(
    all(os.environ.get(key) for key in ("SIMUMONDE_REFERENCE_ZIP",
                                       "SIMUMONDE_LEGACY_IMPORT_BIN",
                                       "SIMUMONDE_REGIONAL_TOWN_BIN")),
    "private pinned archive and actual native CLI binaries required",
)
class FractionalClockAcceptance(unittest.TestCase):
    def setUp(self):
        self.temp = self.enterContext(tempfile.TemporaryDirectory())
        self.root = Path(self.temp)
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
        serialization = subprocess.run(
            ["node", "--input-type=module", "-e", """
                import {World} from './src/core.mjs';
                const world = new World(4, 7341);
                const fresh = world.serialize();
                world.step();
                process.stdout.write(JSON.stringify([fresh, world.serialize()]));
            """],
            cwd=self.root, capture_output=True, timeout=10, check=True,
        )
        self.fresh, self.stepped = json.loads(serialization.stdout)

    def cli(self, *args, wire=None):
        return subprocess.run(list(map(str, args)), input=wire, capture_output=True,
                              timeout=10, check=False)

    def json_ok(self, *args):
        result = self.cli(*args)
        self.assertEqual(result.returncode, 0, result.stderr)
        return json.loads(result.stdout)

    def options(self, source, *mode):
        return [sys.executable, SCRIPT, source, "--engine", self.engine,
                *mode, "--known-layout", "v0.4.126-central", "--fresh-local-counters"]

    def seed(self, source, dest):
        return self.json_ok(*self.options(source, "--seed-regional-town", dest))

    def test_actual_first_tick_import_and_restart_preserve_exact_fraction(self):
        source, seed, split, direct = (self.root / name for name in
                                      ("actual.json", "seed", "split", "direct"))
        source.write_text(json.dumps(self.stepped), encoding="utf-8")
        historical = source.read_bytes()
        instant = self.stepped["time"]
        self.assertEqual(instant, 28801.2)
        self.assertEqual(self.stepped["tickCount"], 1)
        checked = self.json_ok(*self.options(source, "--check-regional-town"))
        self.assertEqual(checked["status"], "compatible")
        self.assertEqual(MOTION_TIME.pack(self.seed(source, seed)["time"]), MOTION_TIME.pack(instant))
        self.seed(source, direct)
        before = seed.read_bytes()
        cli = [self.town, "--legacy-central", "4"]
        initial = self.json_ok(*cli, "status", seed)
        self.assertEqual(MOTION_TIME.pack(initial["sim_time_s"]), MOTION_TIME.pack(instant))
        self.assertEqual(initial["regional_period"], self.stepped["lastEconomyAt"])
        partial = self.json_ok(*cli, "split", seed, split, 1)
        self.assertEqual(MOTION_TIME.pack(partial["sim_time_s"]), MOTION_TIME.pack(instant + 0.5))
        resumed = self.json_ok(*cli, "advance", split, 1)
        self.assertEqual(MOTION_TIME.pack(resumed["sim_time_s"]), MOTION_TIME.pack(instant + 1))
        self.assertEqual(resumed, self.json_ok(*cli, "advance", direct, 2))
        self.assertEqual(split.read_bytes(), direct.read_bytes())
        self.assertEqual(self.json_ok(*cli, "status", split)["sim_time_s"], instant + 1)
        self.assertEqual(seed.read_bytes(), before)
        self.assertEqual(source.read_bytes(), historical)

    def test_old_integer_wires_and_bad_exact_clock_encodings(self):
        spec = importlib.util.spec_from_file_location("legacy_import", SCRIPT)
        tool = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(tool)
        old = tool.joined_frame(self.fresh, tool.projection(self.fresh))
        self.assertEqual(old[:8], b"SMEV3T03")
        offset = 12 + struct.unpack_from("<I", old, 8)[0] + struct.calcsize("<QQIddBBQQ")
        self.assertEqual(old[offset:offset + 12], bytes(12))
        integer_checkpoints = []
        for version, removed in ((1, 12), (2, 4), (3, 0)):
            wire = f"SMEV3T0{version}".encode() + old[8:offset + 12 - removed] + old[offset + 12:]
            target = self.root / f"old-{version}"
            result = self.cli(self.engine, "seed-regional-town", target, wire=wire)
            self.assertEqual(result.returncode, 0, result.stderr)
            integer_checkpoints.append(target.read_bytes())
        self.assertEqual(integer_checkpoints, [integer_checkpoints[0]] * 3)
        new = tool.joined_frame(self.stepped, tool.projection(self.stepped))
        self.assertEqual(new[:8], b"SMEV3T04")
        time_offset = 12 + struct.unpack_from("<I", new, 8)[0]
        self.assertEqual(MOTION_TIME.unpack_from(new, time_offset)[0], self.stepped["time"])
        for invalid in (float("nan"), float("inf"), -0.5, 28801.0, 28803.2, 1e16):
            with self.subTest(invalid=invalid):
                changed = bytearray(new)
                MOTION_TIME.pack_into(changed, time_offset, invalid)
                target = self.root / "never-created"
                result = self.cli(self.engine, "seed-regional-town", target, wire=changed)
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(result.stdout, b"")
                self.assertFalse(target.exists())

    def test_future_fractional_wait_and_future_fiscal_period_refused(self):
        targets = (
            ({"serviceWaiting": [[1, 28801.3]]}, "food service wait time"),
            ({"lastEconomyAt": 28802}, "one economy period"),
            ({"lastEconomyAt": 28800.25}, "lastEconomyAt must be"),
        )
        for mutation, expected in targets:
            with self.subTest(mutation=mutation):
                source = self.root / "invalid.json"
                source.write_text(json.dumps(self.stepped | mutation), encoding="utf-8")
                target = self.root / "never-created"
                result = self.cli(*self.options(source, "--seed-regional-town", target))
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(result.stdout, b"")
                self.assertIn(expected.encode(), result.stderr)
                self.assertFalse(target.exists())


if __name__ == "__main__":
    unittest.main()
