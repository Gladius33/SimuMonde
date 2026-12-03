"""Optional acceptance with the private measured v0.4.126 serializer."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "import-legacy-economy.py"


class JoinedTownImport(unittest.TestCase):
    def run_seed(self, source, output, *options):
        return subprocess.run(
            [sys.executable, str(SCRIPT), str(source), "--engine",
             os.environ["SIMUMONDE_LEGACY_IMPORT_BIN"], "--seed-regional-town", str(output),
             "--fresh-local-counters", *options],
            capture_output=True, timeout=10,
        )

    def test_requires_layout_and_preserves_owned_checkpoint(self):
        source = os.environ.get("SIMUMONDE_LEGACY_TOWN_JSON")
        if not source:
            self.skipTest("private actual historical serializer output not supplied")
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "joined"
            self.assertNotEqual(self.run_seed(source, path).returncode, 0)
            self.assertFalse(path.exists())
            result = self.run_seed(source, path, "--known-layout", "v0.4.126-central")
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(json.loads(result.stdout), {
                "scope": "native-regional-town", "action": "seed-fresh-local", "central_building": 0,
                "central_capacity": 5700, "population": 4, "tick": 24, "time": 86399, "treasury": 124,
            })
            before = path.read_bytes()
            self.assertNotEqual(self.run_seed(source, path, "--known-layout", "v0.4.126-central").returncode, 0)
            self.assertEqual(path.read_bytes(), before)

    def test_rejects_data_outside_the_supported_intersection(self):
        source = os.environ.get("SIMUMONDE_LEGACY_TOWN_JSON")
        if not source:
            self.skipTest("private actual historical serializer output not supplied")
        base = Path(source).read_text(encoding="utf-8")
        mutations = [
            lambda d: d.update(serviceWaiting=[[2, 1]]),
            lambda d: d.update(admissionWaiting=[[1, []]]),
            lambda d: d.update(capacityOverrides=[["homes", 10]]),
            lambda d: d.update(modName="other"),
            lambda d: d["arrays"].update(agentIds=[1, 3, 2, 4]),
            lambda d: d["arrays"].update(workSeconds=[0, 0, 0, 1]),
            lambda d: d["arrays"].update(jobs=[2, 1, 0, 1], employer=[2, 1, 0, 1]),
            lambda d: d["arrays"].update(x=[830, 846.1, 100, 100]),
            lambda d: d["arrays"].update(routeCursor=[0, 1, 0, 0]),
        ]
        with tempfile.TemporaryDirectory() as temp:
            source, out = (Path(temp) / name for name in ("bad", "out"))
            for i, change in enumerate(mutations):
                with self.subTest(case=i):
                    data = json.loads(base)
                    change(data)
                    source.write_text(json.dumps(data), encoding="utf-8")
                    result = self.run_seed(source, out, "--known-layout", "v0.4.126-central")
                    self.assertNotEqual(result.returncode, 0)
                    self.assertEqual(result.stdout, b"")
                    self.assertFalse(out.exists())


if __name__ == "__main__":
    unittest.main()
