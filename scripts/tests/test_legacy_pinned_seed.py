"""Private capture pins gate the existing frozen v3-to-joined seed command."""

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
ARCHIVE_HASH = "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab"
MAX_ARCHIVE = 2 * 1024 * 1024
ARRAYS = (
    "activity agentIds employer energy energyAcc goalX goalY health homeX homeY "
    "hunger hungerAcc jobs lastUpdate nextDecision routeCount routeCursor routeNodes "
    "social socialAcc state wallet workSeconds x y"
).split()
CORE = "time tickCount playerX playerY treasury food medicine production treated farmYield".split()


def call(*args, check=False, **kwargs):
    return subprocess.run(list(map(str, args)), capture_output=True, timeout=30, check=check, **kwargs)


def encode(value):
    return json.dumps(value, separators=(",", ":"), sort_keys=True).encode("utf-8")


class PinnedSeed(unittest.TestCase):
    def json_ok(self, *args):
        result = call(*args)
        self.assertEqual(result.returncode, 0, result.stderr)
        return json.loads(result.stdout)

    def pins(self, source, journal, *extra):
        report = self.json_ok(sys.executable, SCRIPT, source, "--audit-legacy-journal",
                              "--legacy-journal", journal, "--emit-audit-pins", *extra)
        self.assertEqual(report["status"], "verified")
        self.assertFalse(report["publishes_state"])
        return report["pins"]

    def seed(self, source, destination, engine, *extra):
        return call(sys.executable, SCRIPT, source, "--seed-regional-town", destination,
                    "--known-layout", "v0.4.126-central", "--fresh-local-counters",
                    "--engine", engine, *extra)

    def assert_pin_refused(self, result, destination, expected_bytes=None):
        self.assertNotEqual(result.returncode, 0, result.stdout)
        self.assertEqual(result.stdout, b"")
        self.assertIn(b"pins", result.stderr.lower())
        if expected_bytes is None:
            self.assertFalse(destination.exists())
        else:
            self.assertEqual(destination.read_bytes(), expected_bytes)

    def test_public_foreign_or_invalid_pins_refuse_before_native_engine_is_needed(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            base, journal, pins, destination = (root / name for name in
                ("base.json", "base.json.journal", "pins.json", "unused.checkpoint"))
            snapshot = dict.fromkeys(CORE, 0) | {
                "v": 3, "capacity": 1,
                "arrays": {name: [0] * (12 if name == "routeNodes" else 1) for name in ARRAYS},
            }
            base.write_bytes(encode(snapshot))
            journal.write_bytes(b"")
            valid = self.pins(base, journal)
            changed = valid | {"sha256": valid["sha256"] | {"materialized": "0" * 64}}
            for raw in (encode(changed), b"{", encode(valid | {"records": False}),
                        b" " * 4097, encode(valid | {"secret-unknown-field": 1})):
                with self.subTest(raw_length=len(raw)):
                    pins.write_bytes(raw)
                    result = self.seed(base, destination, root / "no-native-engine",
                                       "--legacy-journal", journal, "--require-capture-pins", pins)
                    self.assert_pin_refused(result, destination)
                    if len(raw) <= 4096:
                        self.assertIn(b"required capture pins did not verify", result.stderr)
                    self.assertNotIn(b"no-native-engine", result.stderr)
                    self.assertNotIn(b"secret-unknown-field", result.stderr)
            pins.write_bytes(encode(valid))
            result = self.seed(base, destination, root / "no-native-engine",
                               "--require-capture-pins", pins)
            self.assert_pin_refused(result, destination)
            self.assertEqual(base.read_bytes(), encode(snapshot))
            self.assertEqual(journal.read_bytes(), b"")

    @unittest.skipUnless(
        all(os.environ.get(key) for key in ("SIMUMONDE_REFERENCE_ZIP",
                                           "SIMUMONDE_LEGACY_IMPORT_BIN",
                                           "SIMUMONDE_REGIONAL_TOWN_BIN")),
        "private pinned archived writer and actual native CLI binaries required",
    )
    def test_archived_frozen_pair_matches_materialized_native_seed_and_never_clobbers(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            with Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]).open("rb") as source:
                data = source.read(MAX_ARCHIVE + 1)
            self.assertLessEqual(len(data), MAX_ARCHIVE)
            self.assertEqual(hashlib.sha256(data).hexdigest(), ARCHIVE_HASH)
            with zipfile.ZipFile(io.BytesIO(data)) as archive:
                for name in archive.namelist():
                    match = re.fullmatch(r"SimuMonde-v0\.4\.126/(src/[a-z][a-z0-9-]*\.mjs|outils/persistence\.mjs)", name)
                    if match:
                        target = root / match[1]
                        target.parent.mkdir(exist_ok=True)
                        target.write_bytes(archive.read(name))
            call(
                "node", "--input-type=module", "-e", """
                    import assert from 'node:assert/strict';
                    import {writeFile} from 'node:fs/promises';
                    import {World} from './src/core.mjs';
                    import {openPersistence} from './outils/persistence.mjs';
                    const world = new World(4,7341);
                    const writer = await openPersistence('base.json');
                    assert.equal((await writer.save(world.serialize())).mode, 'checkpoint');
                    world.step(0.5);
                    world.speed = 2.75;
                    world.paused = true;
                    const next = world.serialize();
                    assert.equal((await writer.save(next)).mode, 'delta');
                    await writeFile('expected.json', JSON.stringify(next));
                """,
                cwd=root, check=True,
                env={key: value for key, value in os.environ.items() if not key.upper().startswith("NODE_")},
            )
            base, journal, expected, pins, output, direct = (root / name for name in
                ("base.json", "base.json.journal", "expected.json", "pins.json", "output", "direct"))
            inputs = {path: (path.read_bytes(), path.stat().st_mtime_ns) for path in (base, journal, expected)}
            pin = self.pins(base, journal, "--expect-materialized", expected)
            self.assertEqual(pin["records"], 1)
            self.assertEqual(pin["evidence"], "verified_frozen_pair")
            exact_pins = encode(pin)
            engine = os.environ["SIMUMONDE_LEGACY_IMPORT_BIN"]
            native = os.environ["SIMUMONDE_REGIONAL_TOWN_BIN"]
            opts = ("--legacy-journal", journal, "--require-capture-pins", pins)

            # A syntactically valid foreign capture may not publish even if
            # the supplied archived World could otherwise seed correctly.
            foreign = pin | {"sha256": pin["sha256"] | {"journal": "0" * 64}}
            pins.write_bytes(encode(foreign))
            mismatch = self.seed(base, output, engine, *opts)
            self.assert_pin_refused(mismatch, output)
            self.assertIn(b"required capture pins did not verify", mismatch.stderr)
            self.assertNotIn(b"0" * 64, mismatch.stderr)
            self.assertEqual(pins.read_bytes(), encode(foreign))

            pins.write_bytes(exact_pins)
            admitted = self.seed(base, output, engine, *opts)
            self.assertEqual(admitted.returncode, 0, admitted.stderr)
            direct_result = self.seed(expected, direct, engine)
            self.assertEqual(direct_result.returncode, 0, direct_result.stderr)
            accepted = output.read_bytes()
            self.assertEqual(accepted, direct.read_bytes())
            status = self.json_ok(native, "--legacy-central", 4, "status", output)
            self.assertEqual(status["playback_rate"], 2.75)
            self.assertIs(status["paused"], True)
            self.assertEqual(status["sim_time_s"], json.loads(expected.read_bytes())["time"])
            retry = self.seed(base, output, engine, *opts)
            self.assertNotEqual(retry.returncode, 0, retry.stdout)
            self.assertEqual(output.read_bytes(), accepted)
            self.assertEqual(pins.read_bytes(), exact_pins)
            pins.write_bytes(encode(foreign))
            self.assert_pin_refused(self.seed(base, output, engine, *opts), output, accepted)
            self.assertEqual(pins.read_bytes(), encode(foreign))
            for path, (raw, timestamp) in inputs.items():
                self.assertEqual(path.read_bytes(), raw)
                self.assertEqual(path.stat().st_mtime_ns, timestamp)


if __name__ == "__main__":
    unittest.main()
