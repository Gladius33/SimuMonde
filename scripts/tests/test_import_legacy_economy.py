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

    def read(self, path, *options):
        return subprocess.run(
            [sys.executable, str(SCRIPT), str(path), "--engine", self.binary, *map(str, options)],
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

    @staticmethod
    def continuation():
        # The source fields are the v0.4.126 measured East continuation.
        data = json.loads(FIXTURE.read_bytes())
        data.update(time=28800, lastEconomyAt=28800, eastWageCursor=0,
                    centralSuspended=False, eastSuspended=False,
                    dissolvedFirms=[], liquidatingFirms=[], capacityOverrides=[],
                    wageRemainders=[])
        data["arrays"].update(jobs=[2, 0, 0, 1], employer=[2, 0, 0, 1],
                              activity=[0, 0, 0, 0], workSeconds=[0, 0, 0, 0])
        return data

    def advance(self, src, dst, at, *extra, east="open"):
        return self.read(src, "--advance-east", dst, "--at", at, "--route", "connected",
                         "--east", east, "--central", "open", *extra)

    def verify_east(self, source, directory):
        root = Path(directory)
        seed, step, direct, resumed, replay = (
            root / name for name in ("seed", "step", "direct", "resumed", "replay")
        )
        initial = self.read(source, "--seed-east", seed)
        self.assertEqual(initial.returncode, 0, initial.stderr)
        state = json.loads(initial.stdout)
        self.assertEqual(state["action"], "seed-fresh-local")
        self.assertEqual(state["ledger_seq"], 0)
        self.assertEqual(state["claim_totals"], [8, 0, 7, 9])

        original = seed.read_bytes()
        first = self.advance(seed, step, 29099)
        self.assertEqual(first.returncode, 0, first.stderr)
        self.assertFalse(json.loads(first.stdout)["applied"])
        a = self.advance(seed, direct, 29100)
        b = self.advance(step, resumed, 29100)
        self.assertEqual(a.returncode, 0, a.stderr)
        self.assertEqual(b.returncode, 0, b.stderr)
        self.assertEqual(a.stdout, b.stdout)
        self.assertEqual(direct.read_bytes(), resumed.read_bytes())
        done = json.loads(b.stdout)
        self.assertEqual((done["paid"], done["bought"]), (9, 3))
        self.assertEqual(done["market"], [0, 3, 4])
        self.assertEqual(done["farm"], [8, 120])
        self.assertEqual(done["wallets"], [102, 97, 35, 47])
        self.assertEqual(done["ledger_seq"], 2)
        self.assertEqual(done["claim_totals"], [8, 0, 7, 0])
        c = self.advance(resumed, replay, 29100)
        self.assertEqual(c.returncode, 0, c.stderr)
        self.assertFalse(json.loads(c.stdout)["applied"])
        self.assertEqual(resumed.read_bytes(), replay.read_bytes())
        self.assertEqual(seed.read_bytes(), original)
        refusal = self.advance(seed, seed, 29100)
        self.assertNotEqual(refusal.returncode, 0)
        self.assertEqual(refusal.stdout, b"")
        self.assertEqual(seed.read_bytes(), original)

    def test_seed_and_reopen_real_archived_continuation_observation(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "legacy.json"
            path.write_text(json.dumps(self.continuation()), encoding="utf-8")
            self.verify_east(path, temp)

    def test_actual_serializer_can_seed_market(self):
        path = os.environ.get("SIMUMONDE_LEGACY_V3_SAVE")
        if not path:
            self.skipTest("private actual World.serialize output was not supplied")
        with tempfile.TemporaryDirectory() as temp:
            self.verify_east(path, temp)

    def test_exact_work_and_old_debtor_remainder_reach_actual_closure(self):
        data = self.continuation()
        data["arrays"]["jobs"][2] = 3
        data["arrays"]["employer"][2] = 5
        data["arrays"]["activity"][2] = 1
        data["arrays"]["workSeconds"][2] = 399.5
        data["wageRemainders"] = [[22, 0.5]]
        with tempfile.TemporaryDirectory() as temp:
            source, seed, output = (Path(temp) / n for n in ("legacy", "seed", "output"))
            source.write_text(json.dumps(data), encoding="utf-8")
            initial = self.read(source, "--seed-east", seed)
            self.assertEqual(initial.returncode, 0, initial.stderr)
            result = self.advance(seed, output, 29100, "--close-slot", 2, east="closed")
            self.assertEqual(result.returncode, 0, result.stderr)
            state = json.loads(result.stdout)
            self.assertEqual(state["wallets"], [102, 97, 36, 47])
            self.assertEqual((state["paid"], state["bought"]), (10, 0))
            self.assertEqual(state["market"][0], 2)

    def test_bad_extra_inputs_leave_no_checkpoint_or_stdout(self):
        mutations = [
            lambda d: d.update(time=28800.5),
            lambda d: d.update(lastEconomyAt=28500),
            lambda d: d.update(eastWageCursor=4),
            lambda d: d.update(eastSuspended=True),
            lambda d: d.update(centralSuspended=0),
            lambda d: d.update(capacityOverrides=[["market-east", 0]]),
            lambda d: d.update(liquidatingFirms=[5]),
            lambda d: d.update(wageRemainders=[[20, 2], [20, 3]]),
            lambda d: d.update(wageRemainders=[[20, 400]]),
            lambda d: d["arrays"].update(workSeconds=[0, 0, 0, 0.1]),
            lambda d: d["arrays"].update(activity=[0, 0, 0, 7]),
            lambda d: d["arrays"].update(employer=[2, 5, 0, 1]),
            lambda d: d["arrays"].pop("jobs"),
        ]
        with tempfile.TemporaryDirectory() as temp:
            source, dest = (Path(temp) / n for n in ("legacy", "new"))
            for i, mutate in enumerate(mutations):
                with self.subTest(case=i):
                    data = self.continuation()
                    mutate(data)
                    source.write_text(json.dumps(data), encoding="utf-8")
                    result = self.read(source, "--seed-east", dest)
                    self.assertNotEqual(result.returncode, 0)
                    self.assertEqual(result.stdout, b"")
                    self.assertFalse(dest.exists())


if __name__ == "__main__":
    unittest.main()
