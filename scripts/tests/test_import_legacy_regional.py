"""Set SIMUMONDE_LEGACY_IMPORT_BIN to the economy,navigation Rust executable."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "import-legacy-economy.py"


def measured():
    # Selected numbers measured on an archived World(4).serialize() sample.
    # This dict is not a full recorded World and contains no archived source.
    return {
        "v": 3, "capacity": 4, "treasury": 130, "businessCash": [0, 0, 0, 200],
        "food": 0, "foodPrice": 4, "farmStock": 10, "sales": 2, "wagesPaid": 11,
        "ledgerSeq": 3, "legacyWageArrears": [[4, 4], [8, 5], [12, 9], [13, 4]],
        "eastWageArrears": [], "time": 86100, "lastEconomyAt": 86100,
        "arrays": {"wallet": [65531, 100, 35, 47], "jobs": [2, 0, 0, 1],
                   "employer": [2, 0, 0, 1], "activity": [0, 0, 0, 0],
                   "workSeconds": [0, 0, 0, 0]},
        "legacyWageCursor": [0, 2, 1, 3], "wageRemainders": [],
        "centralSuspended": False, "eastSuspended": False, "capacityOverrides": [],
        "liquidatingFirms": [], "dissolvedFirms": [], "closedRoads": [],
        "supplyBlockedPeriods": 0, "taxDay": 0, "taxRevenue": 7,
        "publicBudgetDay": 0, "essentialAidSpent": [120, 120],
    }


class LegacyRegional(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.binary = os.environ.get("SIMUMONDE_LEGACY_IMPORT_BIN")
        if not cls.binary:
            raise RuntimeError("set SIMUMONDE_LEGACY_IMPORT_BIN to the compiled importer")

    def read(self, source, *options):
        return subprocess.run(
            [sys.executable, str(SCRIPT), str(source), "--engine", self.binary, *map(str, options)],
            capture_output=True, timeout=10,
        )

    def seed(self, source, dest):
        return self.read(source, "--seed-regional", dest, "--fresh-local-counters")

    def advance(self, src, dest, at, clinic="open"):
        return self.read(src, "--advance-regional", dest, "--at", at,
                         "--central", "open", "--clinic", clinic)

    def state(self, output):
        self.assertEqual(output.returncode, 0, output.stderr)
        return json.loads(output.stdout)

    def exercise(self, source, tmp):
        root = Path(tmp)
        seed, mid, direct, resumed, replay = (
            root / name for name in ("seed", "mid", "direct", "resumed", "replay")
        )
        before = self.state(self.seed(source, seed))
        self.assertEqual(before["action"], "seed-fresh-local")
        self.assertEqual([before[k] for k in ("treasury", "tax_revenue", "public_sequence")],
                         [130, 7, 3])
        self.assertEqual(before["wallets"], [65531, 100, 35, 47])
        self.assertEqual(before["claim_totals"], [4, 5, 13])
        self.assertEqual(before["wages_paid"], [0, 0, 0])
        self.assertEqual(before["spent"], [120, 120])

        self.assertEqual(self.state(self.advance(seed, mid, 86399))["action"], "observed")
        a = self.state(self.advance(seed, direct, 86400))
        self.assertEqual(a, self.state(self.advance(mid, resumed, 86400)))
        self.assertEqual(direct.read_bytes(), resumed.read_bytes())
        self.assertEqual([a[k] for k in ("treasury", "tax_revenue", "public_sequence")],
                         [123, 9, 9])
        self.assertEqual(a["wallets"], [65535, 104, 35, 47])
        self.assertEqual(a["claim_totals"], [0, 5, 9])
        self.assertEqual(a["farm"], [10, 0])
        self.assertEqual(a["market"], [184, 10])
        self.assertEqual(a["clinic_cash"], 5)
        self.assertEqual(a["wages_paid"], [4, 0, 4])
        self.assertEqual(a["spent"], [4, 5])

        self.assertEqual(self.state(self.advance(resumed, replay, 86400))["action"], "observed")
        self.assertEqual(resumed.read_bytes(), replay.read_bytes())
        original = seed.read_bytes()
        denied = self.advance(seed, seed, 86400)
        self.assertNotEqual(denied.returncode, 0)
        self.assertEqual(denied.stdout, b"")
        self.assertEqual(seed.read_bytes(), original)

    def test_seed_and_reopen_measured_economy(self):
        with tempfile.TemporaryDirectory() as tmp:
            source = Path(tmp) / "legacy"
            source.write_text(json.dumps(measured()), encoding="utf-8")
            self.exercise(source, tmp)

    def test_actual_serializer_when_available(self):
        path = os.environ.get("SIMUMONDE_LEGACY_REGIONAL_SAVE")
        if not path:
            self.skipTest("private actual historical serializer output not supplied")
        with tempfile.TemporaryDirectory() as tmp:
            self.exercise(path, tmp)

    def test_archived_road_key_drives_real_blocked_route(self):
        data = measured()
        data["closedRoads"] = [24]  # 1*14+10 isolates the Farm junction
        data["supplyBlockedPeriods"] = 2
        with tempfile.TemporaryDirectory() as tmp:
            source, seed, output = (Path(tmp) / name for name in ("legacy", "seed", "advanced"))
            source.write_text(json.dumps(data), encoding="utf-8")
            before = self.state(self.seed(source, seed))
            self.assertEqual((before["closed_edges"], before["blocked_periods"]), (1, 2))
            after = self.state(self.advance(seed, output, 86400))
            self.assertEqual(after["farm"], [0, 10])
            self.assertEqual(after["market"][1], 0)
            self.assertEqual(after["blocked_periods"], 3)

    def test_unsupported_states_create_no_output(self):
        mutations = [
            lambda d: d.pop("taxDay"),
            lambda d: d.update(publicBudgetDay=1),
            lambda d: d.update(essentialAidSpent=[121, 0]),
            lambda d: d.update(legacyWageCursor=[0, 4, 0, 0]),
            lambda d: d.update(closedRoads=[24, 24]),
            lambda d: d.update(closedRoads=[25]), # not an edge
            lambda d: d.update(capacityOverrides=[["farm", 1]]),
            lambda d: d.update(wageRemainders=[[4, 1]]),
            lambda d: d["arrays"].update(workSeconds=[1, 0, 0, 0]),
        ]
        with tempfile.TemporaryDirectory() as tmp:
            source, dest = (Path(tmp) / name for name in ("legacy", "output"))
            source.write_text(json.dumps(measured()), encoding="utf-8")
            rejected = self.read(source, "--seed-regional", dest)
            self.assertNotEqual(rejected.returncode, 0)
            for i, change in enumerate(mutations):
                with self.subTest(case=i):
                    data = measured()
                    change(data)
                    source.write_text(json.dumps(data), encoding="utf-8")
                    result = self.seed(source, dest)
                    self.assertNotEqual(result.returncode, 0)
                    self.assertEqual(result.stdout, b"")
                    self.assertFalse(dest.exists())


if __name__ == "__main__":
    unittest.main()
