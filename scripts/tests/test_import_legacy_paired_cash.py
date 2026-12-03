"""Actual archived Central/East obligations into the native paired cash owner."""

import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]
SCRIPT = SCRIPTS / "import-legacy-economy.py"


def call(*args, **options):
    return subprocess.run(list(map(str, args)), capture_output=True, timeout=30, check=False, **options)


@unittest.skipUnless(
    all(os.environ.get(key) for key in ("SIMUMONDE_REFERENCE_ZIP", "SIMUMONDE_LEGACY_IMPORT_BIN")),
    "actual pinned archive and native importer required",
)
class ArchivedPairedCash(unittest.TestCase):
    def setUp(self):
        self.temp = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.engine = Path(os.environ["SIMUMONDE_LEGACY_IMPORT_BIN"]).resolve()
        spec = importlib.util.spec_from_file_location("archive_reference", SCRIPTS / "verify-reference-browser.py")
        support = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(support)
        self.reference = support.extract_reference(
            Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), self.temp
        )
        self.source = self.temp / "paired.json"
        archived = subprocess.run(
            ["node", "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {World} from './src/core.mjs';
                const world = new World(6,7341);
                world.treasury=0;
                world.time=29098;
                world.openMarketAccount('market-east');
                assert.equal(world.payrollFirm(5),3);
                assert.equal(world.payWage(5),0);
                assert(world.assignMarketWorker(5,'market-east'));
                assert.equal(world.payrollFirm(5),5);
                assert.equal(world.payWage(5),0);
                world.wallet[5]=65531;
                world.businessCash[1]=17;
                world.businessCash[3]=30;
                world.food=4;
                world.farmStock=10;
                Object.assign(world.marketAccounts.get('market-east'),{cash:60,stock:7,price:4});
                world.legacyWageCursor[3]=2;
                world.wageCursor=4;
                assert(world.setRoadClosed(0,1,true));
                const snapshot=world.serialize();
                assert.deepEqual(snapshot.legacyWageArrears,[[23,3]]);
                assert.deepEqual(snapshot.eastWageArrears,[[5,3]]);
                assert.equal(snapshot.ledgerSeq,0);
                assert.equal(snapshot.wagesPaid,0);
                process.stdout.write(JSON.stringify(snapshot));
            """],
            cwd=self.reference, capture_output=True, timeout=15, check=True,
            env={key: value for key, value in os.environ.items()
                 if not key.upper().startswith("NODE_")},
        )
        self.source.write_bytes(archived.stdout)

    def invoke(self, source, destination, layout="v0.4.126-paired-cash"):
        return call(sys.executable, SCRIPT, source, "--engine", self.engine,
                    "--seed-paired-cash", destination, "--known-layout", layout)

    def test_explicit_pair_seed_and_restarted_paired_owner(self):
        original = self.source.read_bytes()
        destination = self.temp / "native-paired"
        created = self.invoke(self.source, destination)
        self.assertEqual(created.returncode, 0, created.stderr)
        self.assertEqual(json.loads(created.stdout), {
            "scope": "native-paired-market-cash", "action": "seed", "last_period": 28800,
            "observed_through": 29098, "population": 6, "market_claims": 2,
        })
        bytes_before = destination.read_bytes()
        self.assertEqual(bytes_before[12:20], b"SMPAIR01")
        self.assertNotEqual(self.invoke(self.source, destination).returncode, 0)
        self.assertEqual(destination.read_bytes(), bytes_before)
        runner = os.environ.get("SIMUMONDE_LEGACY_PAIRED_CASH_TEST_BIN")
        if runner:
            result = call(Path(runner).resolve(), "--exact",
                          "archived_paired_cash_seed_survives_separate_owner_processes",
                          env=os.environ | {"SIMUMONDE_LEGACY_PAIRED_CASH_SEED": str(destination)})
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn(b"1 passed", result.stdout)
            self.assertEqual(destination.read_bytes(), bytes_before)
        self.assertEqual(self.source.read_bytes(), original)

    def test_unsupported_fiscal_lifecycle_work_receipts_and_unowned_debt_refuse(self):
        base = json.loads(self.source.read_bytes())
        target = self.temp / "not-created"
        wrong_layout = self.invoke(self.source, target, "v0.4.126-central")
        self.assertEqual(wrong_layout.returncode, 2)
        self.assertFalse(target.exists())
        for fields, reason in (
            ({"treasury": 1}, b"nonzero historical treasury"),
            ({"sales": 1}, b"nonzero historical sales"),
            ({"legacyWageArrears": [[11, 3]]}, b"nonmarket debtor"),
            ({"serviceWaiting": [[1, 29098]]}, b"historical serviceWaiting"),
            ({"commandReceipts": [["synth-retained-0001", "f" * 64, {"ok": True}]]},
             b"cannot preserve their idempotency"),
            ({"eastSuspended": True}, b"suspension"),
            ({"liquidatingFirms": [3]}, b"historical liquidatingFirms"),
            ({"unmappedOwner": True}, b"unknown World fields"),
            ({"extraMarketAccounts": []}, b"account"),
            ({"time": 29100}, b"no missed period"),
        ):
            with self.subTest(reason=reason):
                source = self.temp / "invalid.json"
                source.write_text(json.dumps(base | fields), encoding="utf-8")
                result = self.invoke(source, target)
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(result.stdout, b"")
                self.assertIn(reason, result.stderr)
                self.assertNotIn(b"synth-retained-0001", result.stderr)
                self.assertFalse(target.exists())
        base["arrays"]["workSeconds"][5] = 60
        source.write_text(json.dumps(base), encoding="utf-8")
        result = self.invoke(source, target)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(b"active or unposted work", result.stderr)
        self.assertFalse(target.exists())


if __name__ == "__main__":
    unittest.main()
