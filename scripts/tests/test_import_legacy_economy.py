"""Rust/Python integration. Set SIMUMONDE_LEGACY_IMPORT_BIN to the built engine.

The fixture is a minimal JSON rendering of measured TSV fields, not a World
save. To exercise a private real serializer output, additionally set
SIMUMONDE_LEGACY_V3_SAVE to a World(4) save with the same economy observations.
"""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "scripts" / "import-legacy-economy.py"
FIXTURE = ROOT / "fixtures" / "legacy-economy-v3-observation.json"


class LegacyEconomy(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.binary = os.environ.get("SIMUMONDE_LEGACY_IMPORT_BIN")
        if not cls.binary:
            raise RuntimeError("set SIMUMONDE_LEGACY_IMPORT_BIN to the compiled economy importer")

    def read(self, path):
        return subprocess.run(
            [sys.executable, str(SCRIPT), str(path), "--engine", self.binary],
            capture_output=True, timeout=10,
        )

    def assert_sample(self, result):
        self.assertEqual(result.returncode, 0, result.stderr)
        state = json.loads(result.stdout)
        self.assertEqual(state, {
            "scope": "economy-v3",
            "capacity": 4,
            "treasury": 5988,
            "farm_stock": 123,
            "farm_cash": 5,
            "clinic_cash": 6,
            "global_sales": 0,
            "global_wages_paid": 0,
            "global_ledger_seq": 1,
            "central": {"stock": 22, "cash": 45, "price": 3},
            "east": {"stock": 0, "cash": 12, "price": 2},
            "wallets": [102, 88, 35, 47],
            "claims": [
                {"firm": "farm", "slot": 0, "due": 8},
                {"firm": "market", "slot": 2, "due": 7},
                {"firm": "market-east", "slot": 1, "due": 9},
            ],
        })

    def test_numeric_observation_uses_real_typed_rust_import(self):
        self.assert_sample(self.read(FIXTURE))

    def test_private_actual_serializer_output_when_available(self):
        path = os.environ.get("SIMUMONDE_LEGACY_V3_SAVE")
        if not path:
            self.skipTest("private actual World.serialize output was not supplied")
        self.assert_sample(self.read(path))

    def test_central_only_omits_the_optional_extra_market(self):
        data = json.loads(FIXTURE.read_bytes())
        del data["extraMarketAccounts"]
        data["eastWageArrears"] = []
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "central.json"
            path.write_text(json.dumps(data), encoding="utf-8")
            result = self.read(path)
            self.assertEqual(result.returncode, 0, result.stderr)
            state = json.loads(result.stdout)
            self.assertIsNone(state["east"])
            self.assertEqual([x["firm"] for x in state["claims"]], ["farm", "market"])

    def test_missing_duplicate_capacity_shape_range_and_unsupported_rejected(self):
        prefix = FIXTURE.read_text(encoding="utf-8")
        candidates = [
            prefix.replace('"v": 3', '"v": 3, "\\u0076": 3'),
            prefix.replace('"wallet":', '"wallet": [], "wallet":'),
            prefix.replace('"v": 3', '"v": 2'),
            prefix.replace('"food": 22,', ''),
            prefix.replace('"eastWageArrears": [[1, 9]],', ''),
            prefix.replace('22,', '22.0,', 1),
            prefix.replace('22,', 'NaN,', 1),
            prefix.replace('[4, 8], [14, 7]', '[4, 8], [4, 7]'),
            prefix.replace('[1, 9]', '[4, 9]'),
            prefix.replace('[1, 9]', '[1, 0]'),
            prefix.replace('102, 88, 35, 47', '102, 88, 35, 65536'),
            prefix.replace('102, 88, 35, 47', '102, 88, 35'),
            prefix.replace('5988', '9007199254740992'),
            prefix.replace('market-east', 'mystery-market'),
            prefix.replace('"capacity": 4', '"capacity": 100001'),
        ]
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "bad.json"
            for i, data in enumerate(candidates):
                with self.subTest(case=i):
                    path.write_text(data, encoding="utf-8")
                    result = self.read(path)
                    self.assertNotEqual(result.returncode, 0)
                    self.assertEqual(result.stdout, b"")
                    self.assertEqual(path.read_text(encoding="utf-8"), data)
            with path.open("wb") as stream:
                stream.truncate(16 * 1024 * 1024 + 1)
            oversized = self.read(path)
            self.assertNotEqual(oversized.returncode, 0)
            self.assertEqual(oversized.stdout, b"")
            self.assertIn(b"16 MiB", oversized.stderr)


if __name__ == "__main__":
    unittest.main()
