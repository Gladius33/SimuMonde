"""Public and SHA-pinned archived clock metadata proofs, with no native import."""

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


SCRIPT = Path(__file__).resolve().parents[1] / "inspect-legacy-world-clock.py"
HASH = "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab"
MAX_ARCHIVE = 2 * 1024 * 1024
CLASSIC = "x y goalX goalY health energy hunger jobs state agentIds wallet".split()
CORE = "playerX playerY treasury food medicine production treated farmYield".split()
REPORT_KEYS = {"schema", "scope", "version", "tickCount", "time", "speed", "paused", "defaulted"}


def sample():
    return dict.fromkeys(CORE, 0) | {"v": 1, "capacity": 1, "time": 10.25, "tickCount": 17,
                                    "arrays": {key: [0] for key in CLASSIC}}


def command(path, *args):
    return subprocess.run([sys.executable, SCRIPT, path, *args], capture_output=True, timeout=15, check=False)


class WorldClockInspection(unittest.TestCase):
    def assert_rejected(self, path):
        output = command(path)
        self.assertEqual(output.returncode, 2, output.stderr)
        self.assertEqual(output.stdout, b"")
        self.assertNotIn(str(path).encode(), output.stderr)

    def test_public_snapshot_discloses_only_metadata(self):
        # A newly written NTFS fixture may safely fail the file-identity
        # guard; this public positive case uses already-published bytes.
        source = SCRIPT.parents[1] / "fixtures" / "legacy-clock-bare-v1.json"
        original = source.read_bytes()
        before = source.stat().st_mtime_ns
        self.assertIn(b"synthetic-not-for-report", original)
        output = command(source)
        self.assertEqual(output.returncode, 0, output.stderr)
        self.assertEqual(output.stderr, b"")
        self.assertNotIn(b"synthetic-retained-key", output.stdout)
        self.assertNotIn(b"synthetic-not-for-report", output.stdout)
        report = json.loads(output.stdout)
        self.assertEqual(set(report), REPORT_KEYS)
        self.assertEqual(report, {
            "schema": "simumonde-legacy-world-clock-v1", "scope": "metadata-only", "version": 1,
            "tickCount": 17, "time": 10.25, "speed": 0.25, "paused": False, "defaulted": ["paused"],
        })
        self.assertEqual(source.read_bytes(), original)
        self.assertEqual(source.stat().st_mtime_ns, before)

    def test_trusted_bare_pin_binds_complete_buffer_without_disclosure(self):
        # The checked-in synthetic fixture is already quiescent when Python
        # starts. Fresh NTFS files can safely fail the file-identity guard.
        source = SCRIPT.parents[1] / "fixtures" / "legacy-clock-bare-v1.json"
        original = source.read_bytes()
        pin = hashlib.sha256(original).hexdigest()
        requested = ("--require-base-sha256", pin)
        plain = command(source)
        self.assertEqual(plain.returncode, 0, plain.stderr)
        exact = command(source, *requested)
        self.assertEqual(exact.returncode, 0, exact.stderr)
        self.assertEqual(exact.stdout, plain.stdout)
        self.assertEqual(json.loads(exact.stdout)["time"], 10.25)
        self.assertNotIn(pin.encode(), exact.stdout)
        self.assertEqual(source.read_bytes(), original)
        for new_pin in (pin.upper(), "0" * 64):
            declined = command(source, "--require-base-sha256", new_pin)
            self.assertEqual(declined.returncode, 2, declined.stderr)
            self.assertEqual(declined.stdout, b"")
            self.assertNotIn(new_pin.encode(), declined.stderr)

        # Verify the exact parser against a semantically identical fresh
        # buffer too, without depending on transient NTFS metadata.
        import runpy
        from unittest.mock import patch

        importer = runpy.run_path(str(SCRIPT.with_name("import-legacy-economy.py")))
        guard = importer["captured_native_source"]
        self.assertEqual(json.loads(original), json.loads(original + b" "))
        for raw, accepted in ((original, True), (original + b" ", False)):
            with patch.dict(guard.__globals__, {"historical_source": lambda *a, **k: (raw, None)}):
                if accepted:
                    self.assertEqual(guard(source, None, None, None, base_pin=pin)[0], original)
                else:
                    with self.assertRaisesRegex(importer["LegacyCapturePinError"], "pin did not verify"):
                        guard(source, None, None, None, base_pin=pin)

        with tempfile.TemporaryDirectory() as work:
            copied = Path(work) / "fixture.json"
            copied.write_bytes(original + b" ")
            declined = command(copied, *requested)
            self.assertEqual(declined.returncode, 2, declined.stderr)
            self.assertEqual(declined.stdout, b"")
            self.assertEqual(copied.read_bytes(), original + b" ")
            shadow = copied.with_suffix(".json.journal")
            shadow.write_bytes(b"")
            self.assertEqual(command(copied, *requested).returncode, 2)
            self.assertEqual(list(sorted(Path(work).iterdir())), [copied, shadow])

    def test_malformed_explicit_values_and_unresolved_sidecars_are_refused(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            source = root / "fixture.json"
            for fields in (
                {"speed": None}, {"speed": True}, {"speed": 9}, {"paused": 0},
                {"paused": None}, {"tickCount": 1.5}, {"tickCount": -1},
                {"time": -0.5}, {"time": 2 ** 53}, {"time": float("inf")},
                {"v": True}, {"arrays": {}},
            ):
                with self.subTest(fields=fields):
                    original = json.dumps(sample() | fields).encode()
                    source.write_bytes(original)
                    self.assert_rejected(source)
                    self.assertEqual(source.read_bytes(), original)
            raw = json.dumps(sample()).encode()
            source.write_bytes(raw + b"\n")
            for suffix in (".journal", ".compact"):
                sidecar = root / (source.name + suffix)
                sidecar.write_bytes(b"")
                self.assert_rejected(source)
                self.assertEqual(sidecar.read_bytes(), b"")
                sidecar.unlink()
            staged = root / (source.name + ".new-12")
            staged.write_bytes(raw)
            self.assert_rejected(staged)
            alias = root / "symlink.json"
            try:
                alias.symlink_to(source)
            except (OSError, NotImplementedError):
                return
            self.assert_rejected(alias)

    @unittest.skipUnless(os.name == "posix", "advisory archived writer lock uses POSIX")
    def test_active_writer_lock_refused_without_writes(self):
        import fcntl

        with tempfile.TemporaryDirectory() as work:
            source = Path(work) / "fixture.json"
            raw = json.dumps(sample()).encode()
            source.write_bytes(raw)
            marker = source.with_name(source.name + ".lock")
            marker.write_bytes(b"private marker")
            with marker.open("rb") as held:
                fcntl.flock(held, fcntl.LOCK_EX | fcntl.LOCK_NB)
                self.assert_rejected(source)
            self.assertEqual(source.read_bytes(), raw)
            self.assertEqual(marker.read_bytes(), b"private marker")

    @unittest.skipUnless(os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "private pinned archive required")
    def test_pinned_world_reader_matches_each_version_without_rewriting_inputs(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            with Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]).open("rb") as source:
                data = source.read(MAX_ARCHIVE + 1)
            self.assertLessEqual(len(data), MAX_ARCHIVE)
            self.assertEqual(hashlib.sha256(data).hexdigest(), HASH)
            with zipfile.ZipFile(io.BytesIO(data)) as archive:
                for name in archive.namelist():
                    match = re.fullmatch(r"SimuMonde-v0\.4\.126/(src/[a-z][a-z0-9-]*\.mjs)", name)
                    if match:
                        target = root / match[1]
                        target.parent.mkdir(exist_ok=True)
                        target.write_bytes(archive.read(name))
            subprocess.run(
                ["node", "--input-type=module", "-e", """
                    import assert from 'node:assert/strict';
                    import {writeFile} from 'node:fs/promises';
                    import {World} from './src/core.mjs';
                    const world = new World(4,17);
                    world.step(0.125);
                    const current = world.serialize();
                    current.speed = 8;
                    current.paused = true;
                    for (const [v, remove, speed, paused] of [
                        [1, ['speed','paused'], 1, false],
                        [2, ['speed'], 1, true],
                        [3, [], 8, true],
                    ]) {
                        const state = structuredClone(current);
                        state.v = v;
                        if (v < 3) for (const key of ['routeCount','routeCursor','routeNodes','workSeconds'])
                            delete state.arrays[key];
                        if (v < 2) for (const key of ['homeX','homeY','social','activity','nextDecision',
                          'lastUpdate','employer','hungerAcc','energyAcc','socialAcc']) delete state.arrays[key];
                        for (const key of remove) delete state[key];
                        const restored = World.deserialize(state);
                        assert.equal(restored.speed, speed);
                        assert.equal(restored.paused, paused);
                        assert.equal(restored.time, state.time);
                        assert.equal(restored.tickCount, state.tickCount);
                        await writeFile(v + '.json', JSON.stringify(state));
                        await writeFile(v + '.expected', JSON.stringify({
                            version:v, defaulted:remove, speed:restored.speed, paused:restored.paused,
                            time:restored.time, tickCount:restored.tickCount
                        }));
                    }
                """],
                cwd=root, capture_output=True, timeout=15, check=True,
                env={key: value for key, value in os.environ.items() if not key.upper().startswith("NODE_")},
            )
            for version in (1, 2, 3):
                with self.subTest(version=version):
                    src = root / f"{version}.json"
                    original = src.read_bytes()
                    expected = json.loads((root / f"{version}.expected").read_bytes())
                    result = command(src, "--require-base-sha256", hashlib.sha256(original).hexdigest())
                    self.assertEqual(result.returncode, 0, result.stderr)
                    report = json.loads(result.stdout)
                    self.assertEqual(set(report), REPORT_KEYS)
                    self.assertEqual({key: report[key] for key in expected}, expected)
                    self.assertEqual(src.read_bytes(), original)


if __name__ == "__main__":
    unittest.main()
