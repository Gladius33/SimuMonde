"""Compare read-only diagnosis to actual seed on a private serializer sample."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "import-legacy-economy.py"


class Compatibility(unittest.TestCase):
    def run_import(self, source, *mode):
        return subprocess.run(
            [sys.executable, str(SCRIPT), str(source), "--engine",
             os.environ["SIMUMONDE_LEGACY_IMPORT_BIN"], *mode,
             "--fresh-local-counters", "--known-layout", "v0.4.126-central"],
            capture_output=True, timeout=15,
        )

    def test_exact_seed_validation_without_publication(self):
        actual = os.environ.get("SIMUMONDE_LEGACY_JOURNEY_JSON")
        if not actual:
            self.skipTest("private active archive journey source was not supplied")
        contents = Path(actual).read_bytes()
        with tempfile.TemporaryDirectory() as temp:
            path, out = (Path(temp) / name for name in ("source", "out"))
            variants = [
                (contents, 0, "native_validation", None),
                (b'{"v":3,"v":3}', 2, "json", "duplicate JSON key"),
            ]
            unsupported = json.loads(contents)
            unsupported["capacityOverrides"] = [["market", 0]]
            variants.append((json.dumps(unsupported).encode(), 2, "joined_projection", "capacity"))
            bad_leg = json.loads(contents)
            bad_leg["arrays"]["routeNodes"][13] = 8
            variants.append((json.dumps(bad_leg).encode(), 2, "native_validation", "road leg"))
            for payload, code, stage, reason in variants:
                with self.subTest(stage=stage, reason=reason):
                    path.write_bytes(payload)
                    before = path.stat()
                    check = self.run_import(path, "--check-regional-town")
                    self.assertEqual(check.returncode, code, check.stderr)
                    self.assertEqual(check.stderr, b"")
                    self.assertEqual(self.run_import(path, "--check-regional-town").stdout, check.stdout)
                    report = json.loads(check.stdout)
                    self.assertEqual(report["schema"], "simumonde-legacy-compat-v1")
                    self.assertEqual(report["stage"], stage)
                    self.assertEqual(report["status"], "compatible" if code == 0 else "incompatible")
                    if reason:
                        self.assertIn(reason, report["reason"])
                    else:
                        self.assertNotIn("reason", report)
                    self.assertEqual(list(Path(temp).iterdir()), [path])
                    self.assertEqual(before.st_mtime_ns, path.stat().st_mtime_ns)
                    seed = self.run_import(path, "--seed-regional-town", str(out))
                    self.assertEqual(seed.returncode == 0, code == 0)
                    self.assertEqual(out.exists(), code == 0)
                    if out.exists():
                        old = out.read_bytes()
                        self.assertNotEqual(self.run_import(path, "--seed-regional-town", str(out)).returncode, 0)
                        self.assertEqual(out.read_bytes(), old)
                        out.unlink()
                    self.assertEqual(path.read_bytes(), payload)
        self.assertEqual(Path(actual).read_bytes(), contents)


if __name__ == "__main__":
    unittest.main()
