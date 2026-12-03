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

    def test_cli_continues_imported_seed_across_process_split(self):
        source = os.environ.get("SIMUMONDE_LEGACY_TOWN_JSON")
        cli = os.environ.get("SIMUMONDE_REGIONAL_TOWN_BIN")
        if not source or not cli:
            self.skipTest("private historical serializer output and regional-town executable required")
        with tempfile.TemporaryDirectory() as temp:
            initial, split, direct, unused = (
                Path(temp) / name for name in ("imported town", "split", "direct", "unused")
            )
            for destination in initial, direct:
                seeded = self.run_seed(source, destination, "--known-layout", "v0.4.126-central")
                self.assertEqual(seeded.returncode, 0, seeded.stderr)
                self.assertEqual(json.loads(seeded.stdout)["population"], 4)
            before = initial.read_bytes()

            def run(*args, prefix=("--legacy-central", "4")):
                return subprocess.run([cli, *prefix, *args], capture_output=True, timeout=10)

            def ok(*args):
                result = run(*args)
                self.assertEqual(result.returncode, 0, result.stderr)
                return json.loads(result.stdout)

            status = ok("status", initial)
            self.assertEqual((status["population"], status["tick"], status["treasury"]), (4, 24, 124))
            self.assertEqual(status["sample_ids"], [1, 2, 3, 4])
            self.assertEqual(status["wallets"], [102, 0, 35, 47])
            for prefix in [(), ("--legacy-central", "3"), ("--legacy-central", "100001")]:
                rejected = run("split", initial, unused, "2", prefix=prefix)
                self.assertNotEqual(rejected.returncode, 0)
                self.assertFalse(rejected.stdout)
                self.assertFalse(unused.exists())
                self.assertEqual(initial.read_bytes(), before)

            crossed = ok("split", initial, split, "2")
            self.assertEqual(crossed, ok("advance", direct, "2"))
            saved = split.read_bytes()
            self.assertEqual(saved, direct.read_bytes())
            self.assertEqual(initial.read_bytes(), before)
            self.assertEqual(crossed["treasury"], 123)
            self.assertEqual(crossed["central"], {"stock": 9, "cash": 191, "sales": 1})
            self.assertEqual(crossed["effects"]["served_ids"], [2])
            self.assertEqual(crossed["served_total"], 1)
            self.assertEqual(crossed["wages_paid"], [4, 0])
            self.assertEqual(crossed["sim_time_s"], 86400)
            self.assertEqual(ok("status", split)["central"], crossed["central"])
            self.assertEqual(split.read_bytes(), saved)
            existing = run("split", initial, split, "2")
            self.assertNotEqual(existing.returncode, 0)
            self.assertEqual(split.read_bytes(), saved)
            later = ok("advance", split, "1")
            self.assertEqual(later["central"], crossed["central"])
            self.assertEqual(later["treasury"], crossed["treasury"])
            self.assertEqual(later["wages_paid"], crossed["wages_paid"])
            self.assertEqual(later["served_total"], 0)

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
