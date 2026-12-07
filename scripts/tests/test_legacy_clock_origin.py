"""Exact frozen origin metadata, not imported historical World state."""

import hashlib
import json
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "legacy-clock-origin.py"
READER = runpy.run_path(str(SCRIPT.with_name("legacy-source-reader.py")))


def fixture():
    keys = sorted(READER["CLASSIC_COLUMNS"] | READER["SOCIAL_COLUMNS"] | READER["ROUTE_COLUMNS"])
    body = dict.fromkeys("playerX playerY treasury food medicine production treated farmYield".split(), 0)
    return body | {"v": 3, "capacity": 1, "time": 12.375, "tickCount": 17, "speed": 1, "paused": False,
                   "arrays": {key: [0] * (12 if key == "routeNodes" else 1) for key in keys},
                   "title": "not-for-origin-output"}


def write(path, body):
    raw = json.dumps(body, separators=(",", ":")).encode() + b"\n"
    path.write_bytes(raw)
    return raw, hashlib.sha256(raw).hexdigest()


def call(path, pin, *extra):
    return subprocess.run((sys.executable, "-B", SCRIPT, path, "--source-sha256", pin, *extra),
                          capture_output=True, timeout=15, check=False)


class LegacyClockOriginTests(unittest.TestCase):
    def test_exact_frozen_origin_preserves_the_world_coordinate_without_aliasing_the_scheduler(self):
        with tempfile.TemporaryDirectory() as work:
            source = Path(work) / "frozen.json"
            raw, pin = write(source, fixture())
            result = call(source, pin)
            self.assertEqual((result.returncode, result.stderr), (0, b""))
            body = json.loads(result.stdout)
            self.assertEqual(body["archive_source_sha256"], pin)
            self.assertEqual((body["world_tick"], body["world_time_seconds_f64_be"]), (17, "4028c00000000000"))
            self.assertFalse(body["world_time_reconstructed_from_native_ticks"])
            self.assertTrue(body["native_counters_start_at_zero"])
            self.assertFalse(body["world_state_migrated"])
            self.assertFalse(body["historical_receipts_migrated"])
            self.assertNotIn(b"not-for-origin-output", result.stdout)
            self.assertEqual(source.read_bytes(), raw)

    def test_refuses_bad_pins_receipts_pause_speed_companions_and_unsupported_sources(self):
        with tempfile.TemporaryDirectory() as work:
            source = Path(work) / "frozen.json"

            def refused(pin):
                got = call(source, pin)
                self.assertEqual((got.returncode, got.stdout), (2, b""))
                self.assertNotIn(str(source).encode(), got.stderr)

            for changes in ({"v": 2}, {"time": -0.5}, {"speed": 0.5}, {"speed": True},
                            {"paused": True}, {"paused": 0},
                            {"commandReceipts": [["known-retained-key", "a" * 64, {"ok": True}]]},
                            {"commandReceipts": {}}, {"tickCount": 1.5}):
                with self.subTest(changes=changes):
                    _, pin = write(source, fixture() | changes)
                    refused(pin)
            raw, pin = write(source, fixture())
            refused("f" * 64)
            source.write_bytes(raw + b" ")
            refused(pin)
            source.write_bytes(raw)
            shadow = source.with_suffix(".json.journal")
            shadow.write_bytes(b"")
            refused(pin)
            self.assertEqual(source.read_bytes(), raw)

    def test_build_keeps_one_deterministic_artifact_and_never_clobbers_a_destination(self):
        import struct

        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, one, two = (folder / name for name in ("frozen.json", "one", "two"))
            original, pin = write(source, fixture())
            first = call(source, pin, "--output-handoff", str(one))
            second = call(source, pin, "--output-handoff", str(two))
            self.assertEqual((first.returncode, second.returncode), (0, 0))
            self.assertEqual(first.stdout, second.stdout)
            self.assertEqual(one.read_bytes(), two.read_bytes())
            packet = one.read_bytes()
            self.assertEqual(packet[:8], b"SMLOR001")
            count, clock_count = struct.unpack("<II", packet[8:16])
            self.assertEqual(16 + count + clock_count + 32, len(packet))
            self.assertEqual(hashlib.sha256(packet[:-32]).digest(), packet[-32:])
            self.assertEqual(hashlib.sha256(packet[16+count:-32]).hexdigest(),
                             json.loads(first.stdout)["native_checkpoint_sha256"])
            self.assertNotIn(b"not-for-origin-output", packet)
            refusal = call(source, pin, "--output-handoff", str(one))
            self.assertEqual((refusal.returncode, refusal.stdout), (2, b""))
            self.assertEqual(one.read_bytes(), packet)
            self.assertEqual(source.read_bytes(), original)
            self.assertEqual(sorted(p.name for p in folder.iterdir()), ["frozen.json", "one", "two"])

    def test_verify_and_materialize_rejects_rehashed_false_origin_and_nonfresh_checkpoint(self):
        import struct

        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, artifact, new = (folder / name for name in ("frozen.json", "handoff", "clock"))
            raw, source_pin = write(source, fixture())
            self.assertEqual(call(source, source_pin, "--output-handoff", str(artifact)).returncode, 0)
            packet = artifact.read_bytes()
            count, _ = struct.unpack("<II", packet[8:16])
            def inspect(path, data, *args):
                return call(path, source_pin, "--handoff-sha256", hashlib.sha256(data).hexdigest(), *args)

            held = inspect(artifact, packet)
            self.assertEqual((held.returncode, held.stderr), (0, b""))
            self.assertFalse(json.loads(held.stdout)["new_clock_published"])
            self.assertFalse(new.exists())
            committed = inspect(artifact, packet, "--materialize-clock", str(new))
            self.assertEqual(committed.returncode, 0, committed.stderr)
            expected = packet[16+count:-32]
            self.assertEqual(new.read_bytes(), expected)
            self.assertFalse(json.loads(committed.stdout)["native_clock_started_or_advanced"])
            self.assertEqual(inspect(artifact, packet, "--materialize-clock", str(new)).returncode, 2)

            tampered = folder / "tampered"
            for body in (packet[:-32].replace(b'"world_speed":1', b'"world_speed":2'),
                         packet[:16+count] + b"\x00" + packet[17+count:-32],
                         packet[:-32].replace(source_pin.encode(), b"a"*64)):
                changed = body + hashlib.sha256(body).digest()
                tampered.write_bytes(changed)
                decline = inspect(tampered, changed, "--materialize-clock", str(folder / "bad"))
                self.assertEqual((decline.returncode, decline.stdout), (2, b""))
                self.assertFalse((folder / "bad").exists())
            self.assertEqual(source.read_bytes(), raw)
            self.assertEqual(artifact.read_bytes(), packet)
            self.assertEqual(new.read_bytes(), expected)
