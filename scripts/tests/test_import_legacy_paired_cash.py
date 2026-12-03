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

                const paid = World.deserialize(snapshot);
                assert(paid.buyFood(0,'market'));
                assert(paid.buyFood(1,'market-east'));
                assert(paid.buyFood(2,'market-east'));
                assert(paid.assignEmployment(3,3));
                assert.equal(paid.payWage(3),3);
                assert(paid.assignMarketWorker(3,'market-east'));
                assert.equal(paid.payWage(3),3);
                assert.equal(paid.payWage(3),3);
                paid.farmStock=2;
                assert.equal(paid.restockMarket('market'),2);
                paid.farmStock=2;
                assert.equal(paid.restockMarket('market-east'),2);
                paid.farmStock=10;
                const posted=paid.serialize();
                assert.equal(posted.ledgerSeq,8);
                assert.equal(posted.sales,3);
                assert.equal(posted.wagesPaid,9);
                assert.deepEqual(posted.legacyWageArrears,[[23,3]]);
                assert.deepEqual(posted.eastWageArrears,[[5,3]]);

                const aided=World.deserialize(posted);
                aided.treasury=125;
                aided.tickCount=12;
                aided.wallet.set([1,0,0,0],0);
                aided.hunger[0]=90;
                aided.hunger[2]=95;
                aided.householdTrust.set([35,70,100]);
                const aidSeed=aided.serialize();
                assert.equal(aided.foodAidNeed(0,'market'),3);
                assert(aided.buyFood(0,'market'));
                assert.equal(aided.treasury,122);
                assert.equal(aided.foodAidSpent,3);
                assert.equal(aided.ledgerSeq,10);
                assert.equal(aided.foodAidNeed(2,'market-east'),0);
                assert(!aided.buyFood(2,'market-east'));
                const aidSpent=aided.serialize();

                const backed=World.deserialize(aidSeed);
                backed.wallet[3]=20;
                backed.householdTrust[1]=20;
                assert(backed.buyFood(0,'market'));
                assert(!backed.buyFood(2,'market-east'));
                const backedSeed=backed.serialize();
                assert.equal(backedSeed.ledgerSeq,10);
                assert.equal(backedSeed.treasury,122);
                assert.equal(backedSeed.foodAidSpent,3);
                assert.equal(backedSeed.arrays.wallet[0],0);

                const household=World.deserialize(aidSeed);
                household.treasury=0;
                household.wallet[1]=3;
                const householdSeed=household.serialize();
                assert(household.buyFood(0,'market'));
                assert.equal(household.householdTransfers,3);
                assert.equal(household.householdTrust[0],37);
                assert.equal(household.treasury,0);
                assert.equal(household.ledgerSeq,10);
                assert(!household.buyFood(2,'market-east'));
                const householdSpent=household.serialize();

                const closed=World.deserialize(householdSeed);
                closed.wallet[2]=8;
                closed.activity[5]=1;
                closed.workSeconds[5]=400;
                closed.setBuildingCapacity('market-east',0);
                assert.equal(closed.activity[5],0);
                assert.equal(closed.workSeconds[5],0);
                const closedSeed=closed.serialize();
                assert.deepEqual(closedSeed.capacityOverrides,[['market-east',0]]);
                assert.deepEqual(closedSeed.eastWageArrears,[[5,4]]);
                assert.equal(closedSeed.eastSuspended,false);
                assert(!closed.buyFood(2,'market-east'));
                closed.setBuildingCapacity('market-east',null);
                assert(closed.buyFood(2,'market-east'));
                assert.equal(closed.wallet[2],4);

                const waiting=World.deserialize(householdSeed);
                waiting.wallet.set([20,20,20],0);
                for(const [slot,x,y] of [[0,925,910],[1,926,910],[2,1895,840]]) {
                    waiting.x[slot]=waiting.goalX[slot]=x;
                    waiting.y[slot]=waiting.goalY[slot]=y;
                    waiting.hunger[slot]=75;
                    waiting.routeCount[slot]=waiting.routeCursor[slot]=0;
                    waiting.state[slot]=0;
                    waiting.activity[slot]=slot===0?0:4;
                }
                waiting._serveDestinations(29097.5,29097.5);
                waiting.activity[0]=4;
                waiting._serveDestinations(29097.75,29097.75);
                const waitingSeed=waiting.serialize();
                assert.deepEqual(waitingSeed.serviceWaiting,[[1,29097.75],[3,29097.5],[5,29097.5]]);
                waiting._serveDestinations(29098.15,29098);
                assert.deepEqual([...waiting.wallet.slice(0,3)],[20,16,16]);

                const grown=new World(6,7341);
                grown.treasury=0;
                grown.food=0;
                grown.businessCash[3]=10;
                grown.openMarketAccount('market-east');
                grown.marketAccounts.get('market-east').cash=10;
                grown.plugin({api:1,id:'test.crop',version:'1.0.0',name:'Crop oracle',
                             economy:{farm_yield_multiplier:2}});
                grown.time=29100;
                grown._economy(grown.time);
                assert.equal(grown.production,2);
                assert.equal(grown.food,2);
                assert.equal(grown.produceFood(1),1);
                grown.time=29101;
                const cropSeed=grown.serialize();
                assert.equal(cropSeed.lastEconomyAt,29100);
                assert.equal(cropSeed.production,3);
                assert.equal(cropSeed.farmStock,1);
                assert.equal(cropSeed.ledgerSeq,1);
                const nextCrop=World.deserialize(cropSeed);
                nextCrop.time=29400;
                nextCrop._economy(nextCrop.time);
                assert.equal(nextCrop.production,5);
                assert.equal(nextCrop.farmStock,0);
                assert.equal(nextCrop.food,5);
                assert.equal(nextCrop.businessCash[1],5);
                assert.equal(nextCrop.businessCash[3],5);
                assert.equal(nextCrop.marketAccounts.get('market-east').cash,10);

                const capped=World.deserialize(posted);
                capped.food=200;
                capped.wallet[0]=1000;
                for(let sale=0;sale<97;sale++) assert(capped.buyFood(0,'market'));
                const truncated=capped.serialize();
                assert.equal(truncated.ledger.length,96);
                assert(truncated.ledger[0].seq>1);
                process.stdout.write(JSON.stringify([snapshot,posted,truncated,aidSeed,aidSpent,householdSeed,householdSpent,closedSeed,waitingSeed,backedSeed,cropSeed]));
            """],
            cwd=self.reference, capture_output=True, timeout=15, check=True,
            env={key: value for key, value in os.environ.items()
                 if not key.upper().startswith("NODE_")},
        )
        clean, posted, truncated, aid_seed, aid_spent, household_seed, household_spent, closed_seed, waiting_seed, backed_seed, crop_seed = json.loads(archived.stdout)
        self.source.write_text(json.dumps(clean), encoding="utf-8")
        self.posted = self.temp / "paired-complete-ledger.json"
        self.posted.write_text(json.dumps(posted), encoding="utf-8")
        self.truncated = self.temp / "paired-truncated-ledger.json"
        self.truncated.write_text(json.dumps(truncated), encoding="utf-8")

        self.aid = self.temp / "paired-aid.json"
        self.aid.write_text(json.dumps(aid_seed), encoding="utf-8")
        self.spent = self.temp / "paired-spent.json"
        self.spent.write_text(json.dumps(aid_spent), encoding="utf-8")

        self.households = self.temp / "paired-households.json"
        self.households.write_text(json.dumps(household_seed), encoding="utf-8")
        self.households_spent = self.temp / "paired-households-spent.json"
        self.households_spent.write_text(json.dumps(household_spent), encoding="utf-8")

        self.closed = self.temp / "paired-closed.json"
        self.closed.write_text(json.dumps(closed_seed), encoding="utf-8")

        self.waiting = self.temp / "paired-waiting.json"
        self.waiting.write_text(json.dumps(waiting_seed), encoding="utf-8")

        self.backed = self.temp / "paired-backed-spending.json"
        self.backed.write_text(json.dumps(backed_seed), encoding="utf-8")

        self.crop = self.temp / "paired-crop.json"
        self.crop.write_text(json.dumps(crop_seed), encoding="utf-8")

    def test_archived_farm_production_restarts_at_the_exact_due_frontier(self):
        def seed(source, destination):
            return call(sys.executable, SCRIPT, source, "--engine", self.engine,
                        "--seed-paired-production", destination,
                        "--known-layout", "v0.4.126-paired-production")

        original = self.crop.read_bytes()
        destination = self.temp / "native-crop"
        result = seed(self.crop, destination)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(json.loads(result.stdout)["scope"], "native-paired-market-production")
        saved = destination.read_bytes()
        self.assertEqual(saved[12:20], b"SMPAIR05")
        self.assertNotEqual(seed(self.crop, destination).returncode, 0)
        runner = os.environ.get("SIMUMONDE_LEGACY_PAIRED_CASH_TEST_BIN")
        if runner:
            result = call(Path(runner).resolve(), "--exact",
                          "archived_paired_farm_production_is_not_reapplied",
                          env=os.environ | {
                              "SIMUMONDE_LEGACY_PAIRED_CROP_SEED": str(destination),
                          })
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertIn(b"1 passed", result.stdout)
        self.assertEqual(destination.read_bytes(), saved)
        self.assertEqual(self.crop.read_bytes(), original)
        absent = self.temp / "refused-crop"
        bad = self.temp / "invalid-crop"
        edits = (
            lambda d: d.__setitem__("production", 2),
            lambda d: d.__setitem__("farmStock", 2),
            lambda d: d["businessCash"].__setitem__(1, 1),
            lambda d: d["ledger"].pop(),
            lambda d: d.__setitem__("time", 29400),
            lambda d: d.__setitem__("lastEconomyAt", 29101),
            lambda d: d.__setitem__("farmYield", 1.5),
            lambda d: d["activeMod"]["economy"].__setitem__("unknown", 1),
            lambda d: d.__setitem__("commandReceipts", [["retained", {}]]),
        )
        for index, edit in enumerate(edits):
            with self.subTest(case=index):
                data = json.loads(original)
                edit(data)
                bad.write_text(json.dumps(data), encoding="utf-8")
                self.assertNotEqual(seed(bad, absent).returncode, 0)
                self.assertFalse(absent.exists())
        self.assertFalse(any(path.name.startswith(".simumonde") for path in self.temp.iterdir()))

    def test_previously_spent_aid_reconciles_without_reposting(self):
        def seed(source, destination):
            return call(sys.executable, SCRIPT, source, "--engine", self.engine,
                        "--seed-paired-spent-aid", destination,
                        "--known-layout", "v0.4.126-paired-spent-aid")

        original = self.backed.read_bytes()
        destination = self.temp / "native-spent-aid"
        result = seed(self.backed, destination)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(json.loads(result.stdout)["scope"], "native-paired-market-spent-aid")
        saved = destination.read_bytes()
        self.assertEqual(saved[12:20], b"SMPAIR04")
        self.assertNotEqual(seed(self.backed, destination).returncode, 0)
        runner = os.environ.get("SIMUMONDE_LEGACY_PAIRED_CASH_TEST_BIN")
        if runner:
            result = call(Path(runner).resolve(), "--exact",
                          "archived_paired_spent_aid_is_not_reapplied",
                          env=os.environ | {
                              "SIMUMONDE_LEGACY_PAIRED_SPENT_AID_SEED": str(destination),
                          })
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertIn(b"1 passed", result.stdout)
        self.assertEqual(destination.read_bytes(), saved)
        self.assertEqual(self.backed.read_bytes(), original)
        absent = self.temp / "refused-spent-aid"
        self.assertNotEqual(seed(self.aid, absent).returncode, 0)
        bad = self.temp / "invalid-spent-aid"
        edits = (
            lambda d: d["ledger"].pop(0),
            lambda d: d["ledger"][-2].__setitem__("to", "habitant:2"),
            lambda d: d["ledger"][-2].__setitem__("amount", 4),
            lambda d: d["ledger"][-2].__setitem__("t", 29097),
            lambda d: d.__setitem__("foodAidSpent", 2),
            lambda d: d.__setitem__("treasury", 119),
            lambda d: d["arrays"]["wallet"].__setitem__(0, 1),
            lambda d: d["businessCash"].__setitem__(3, 0),
            lambda d: d.__setitem__("commandReceipts", [["retained", {}]]),
        )
        for index, edit in enumerate(edits):
            with self.subTest(case=index):
                data = json.loads(original)
                edit(data)
                bad.write_text(json.dumps(data), encoding="utf-8")
                self.assertNotEqual(seed(bad, absent).returncode, 0)
                self.assertFalse(absent.exists())
        self.assertFalse(any(path.name.startswith(".simumonde") for path in self.temp.iterdir()))

    def test_archived_waits_are_geometry_qualified_and_keep_actual_age(self):
        def seed(source, destination):
            return call(sys.executable, SCRIPT, source, "--engine", self.engine,
                        "--seed-paired-waiting", destination,
                        "--known-layout", "v0.4.126-paired-waiting")

        original = self.waiting.read_bytes()
        destination = self.temp / "native-waiting"
        result = seed(self.waiting, destination)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(json.loads(result.stdout)["scope"], "native-paired-market-waiting")
        saved = destination.read_bytes()
        self.assertEqual(saved[12:20], b"SMPAIR07")
        self.assertNotEqual(seed(self.waiting, destination).returncode, 0)
        runner = os.environ.get("SIMUMONDE_LEGACY_PAIRED_CASH_TEST_BIN")
        if runner:
            result = call(Path(runner).resolve(), "--exact",
                          "archived_paired_waits_survive_separate_owner_processes",
                          env=os.environ | {
                              "SIMUMONDE_LEGACY_PAIRED_WAITING_SEED": str(destination),
                          })
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertIn(b"1 passed", result.stdout)
        self.assertEqual(destination.read_bytes(), saved)
        self.assertEqual(self.waiting.read_bytes(), original)
        absent = self.temp / "refused-wait"
        edits = (
            lambda d: d["arrays"]["goalX"].__setitem__(2, 925),
            lambda d: d["arrays"]["routeCount"].__setitem__(0, 1),
            lambda d: d["arrays"]["wallet"].__setitem__(0, 0),
            lambda d: d["serviceWaiting"].append([0, 29097.5]),
            lambda d: d["serviceWaiting"].append([1, 29097.5]),
            lambda d: d["serviceWaiting"][0].__setitem__(1, 29099),
            lambda d: d["capacityOverrides"].append(["market-east", 0]),
        )
        for index, edit in enumerate(edits):
            with self.subTest(case=index):
                data = json.loads(original)
                edit(data)
                bad = self.temp / "invalid-wait"
                bad.write_text(json.dumps(data), encoding="utf-8")
                self.assertNotEqual(seed(bad, absent).returncode, 0)
                self.assertFalse(absent.exists())
        self.assertFalse(any(path.name.startswith(".simumonde") for path in self.temp.iterdir()))

    def test_archived_east_closure_is_required_and_restartable(self):
        def seed(source, destination, required="market-east"):
            return call(sys.executable, SCRIPT, source, "--engine", self.engine,
                        "--seed-paired-households", destination,
                        "--known-layout", "v0.4.126-paired-households",
                        "--require-closed-outlet", required)

        original = self.closed.read_bytes()
        destination = self.temp / "native-closed"
        result = seed(self.closed, destination)
        self.assertEqual(result.returncode, 0, result.stderr)
        saved = destination.read_bytes()
        runner = os.environ.get("SIMUMONDE_LEGACY_PAIRED_CASH_TEST_BIN")
        if runner:
            result = call(Path(runner).resolve(), "--exact",
                          "archived_paired_administrative_east_closure_and_reopen",
                          env=os.environ | {
                              "SIMUMONDE_LEGACY_PAIRED_CLOSED_SEED": str(destination),
                          })
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertIn(b"1 passed", result.stdout)
        self.assertEqual(destination.read_bytes(), saved)
        self.assertEqual(self.closed.read_bytes(), original)
        absent = self.temp / "refused-closed"
        for source, outlet in ((self.closed, "market"), (self.households, "market-east")):
            result = seed(source, absent, outlet)
            self.assertNotEqual(result.returncode, 0, result.stdout)
            self.assertIn(b"administrative zero capacity", result.stderr)
            self.assertFalse(absent.exists())
        for field, value in (("eastSuspended", True), ("capacityOverrides", [["market-east", 1]]),
                             ("commandReceipts", [["retained", {}]])):
            with self.subTest(field=field):
                malformed = self.temp / "malformed-closure"
                data = json.loads(original)
                data[field] = value
                malformed.write_text(json.dumps(data), encoding="utf-8")
                self.assertNotEqual(seed(malformed, absent).returncode, 0)
                self.assertFalse(absent.exists())

        # Independent native guard sees the actual open bit, not Python's assertion.
        frame = self.temp / "captured-bridge"
        bridge = self.temp / "capture-engine"
        bridge.write_text("#!/usr/bin/env python3\n"
                          "import os,sys,pathlib\n"
                          "pathlib.Path(os.environ['SM_TEST_CAPTURE']).write_bytes(sys.stdin.buffer.read())\n",
                          encoding="utf-8")
        if os.name == "posix":
            bridge.chmod(0o700)
            result = call(sys.executable, SCRIPT, self.households, "--engine", bridge,
                          "--seed-paired-households", absent,
                          "--known-layout", "v0.4.126-paired-households",
                          env=os.environ | {"SM_TEST_CAPTURE": str(frame)})
            self.assertEqual(result.returncode, 0, result.stderr)
            result = call(self.engine, "seed-paired-households", absent,
                          "--require-closed-outlet", "market-east", input=frame.read_bytes())
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(b"administratively closed", result.stderr)
            self.assertFalse(absent.exists())

    def test_household_funding_restarts_without_a_public_ledger(self):
        def seed(source, destination):
            return call(sys.executable, SCRIPT, source, "--engine", self.engine,
                        "--seed-paired-households", destination,
                        "--known-layout", "v0.4.126-paired-households")

        destination = self.temp / "native-households"
        original = self.households.read_bytes()
        result = seed(self.households, destination)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(json.loads(result.stdout)["scope"], "native-paired-market-households")
        saved = destination.read_bytes()
        self.assertEqual(saved[12:20], b"SMPAIR03")
        self.assertNotEqual(seed(self.households, destination).returncode, 0)
        runner = os.environ.get("SIMUMONDE_LEGACY_PAIRED_CASH_TEST_BIN")
        if runner:
            result = call(Path(runner).resolve(), "--exact",
                          "archived_paired_funding_restarts_and_preserves_boundaries",
                          env=os.environ | {
                              "SIMUMONDE_LEGACY_PAIRED_AID_SEED": str(destination),
                              "SIMUMONDE_LEGACY_PAIRED_HOUSEHOLD_PROFILE": "1",
                          })
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertIn(b"1 passed", result.stdout)
        self.assertEqual(destination.read_bytes(), saved)
        self.assertEqual(self.households.read_bytes(), original)
        absent = self.temp / "refused-households"
        for unsupported in (self.aid, self.households_spent):
            self.assertNotEqual(seed(unsupported, absent).returncode, 0)
            self.assertFalse(absent.exists())
        malformed = self.temp / "malformed-households"
        data = json.loads(original)
        data["householdTrust"] = [35, 101, 100]
        malformed.write_text(json.dumps(data), encoding="utf-8")
        self.assertNotEqual(seed(malformed, absent).returncode, 0)
        self.assertFalse(absent.exists())
        self.assertFalse(any(path.name.startswith(".simumonde") for path in self.temp.iterdir()))

    def test_public_aid_funds_first_eligible_sale_and_preserves_reserve(self):
        def seed(source, target):
            return call(sys.executable, SCRIPT, source, "--engine", self.engine,
                        "--seed-paired-aid", target, "--known-layout", "v0.4.126-paired-aid")

        original = self.aid.read_bytes()
        destination = self.temp / "native-aid"
        self.assertNotEqual(self.invoke(self.aid, destination).returncode, 0)
        created = seed(self.aid, destination)
        self.assertEqual(created.returncode, 0, created.stderr)
        self.assertEqual(json.loads(created.stdout)["scope"], "native-paired-market-aid")
        saved = destination.read_bytes()
        self.assertEqual(saved[12:20], b"SMPAIR04")
        self.assertNotEqual(seed(self.aid, destination).returncode, 0)
        self.assertEqual(destination.read_bytes(), saved)
        runner = os.environ.get("SIMUMONDE_LEGACY_PAIRED_CASH_TEST_BIN")
        if runner:
            result = call(Path(runner).resolve(), "--exact",
                          "archived_paired_funding_restarts_and_preserves_boundaries",
                          env=os.environ | {"SIMUMONDE_LEGACY_PAIRED_AID_SEED": str(destination)})
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertIn(b"1 passed", result.stdout)
        self.assertEqual(destination.read_bytes(), saved)
        self.assertEqual(self.aid.read_bytes(), original)
        absent = self.temp / "refused"
        self.assertNotEqual(seed(self.spent, absent).returncode, 0)
        self.assertFalse(absent.exists())
        for field, value in (("foodAidSpent", 1), ("publicBudgetDay", 1),
                             ("taxRevenue", 1), ("householdTrust", [35, 101, 100])):
            with self.subTest(field=field):
                malformed = self.temp / "malformed"
                data = json.loads(original)
                data[field] = value
                malformed.write_text(json.dumps(data), encoding="utf-8")
                self.assertNotEqual(seed(malformed, absent).returncode, 0)
                self.assertFalse(absent.exists())
        self.assertFalse(any(path.name.startswith(".simumonde") for path in self.temp.iterdir()))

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

    def test_posted_cash_ledger_initializes_each_native_owner_and_restarts(self):
        target = self.temp / "native-posted"
        created = self.invoke(self.posted, target)
        self.assertEqual(created.returncode, 0, created.stderr)
        self.assertEqual(json.loads(created.stdout)["market_claims"], 2)
        original = target.read_bytes()
        runner = os.environ.get("SIMUMONDE_LEGACY_PAIRED_CASH_TEST_BIN")
        if runner:
            result = call(Path(runner).resolve(), "--exact",
                          "archived_paired_cash_seed_survives_separate_owner_processes",
                          env=os.environ | {
                              "SIMUMONDE_LEGACY_PAIRED_CASH_SEED": str(target),
                              "SIMUMONDE_LEGACY_PAIRED_CASH_LEDGER": "present",
                          })
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn(b"1 passed", result.stdout)
            self.assertEqual(target.read_bytes(), original)

    def test_truncated_ambiguous_or_unreconciled_ledger_never_publishes(self):
        target = self.temp / "never-created"
        truncated = self.invoke(self.truncated, target)
        self.assertNotEqual(truncated.returncode, 0)
        self.assertIn(b"full retained historical ledger", truncated.stderr)
        self.assertFalse(target.exists())

        posting = json.loads(self.posted.read_bytes())
        for fields, reason in (
            ({"sales": 2}, b"global sales do not reconcile"),
            ({"wagesPaid": 8}, b"global wages do not reconcile"),
            ({"ledger": [posting["ledger"][1], posting["ledger"][0], *posting["ledger"][2:]]},
             b"sequence is missing, duplicated or reordered"),
            ({"ledger": [posting["ledger"][0] | {"to": "commune"}, *posting["ledger"][1:]]},
             b"ambiguous or unsupported"),
            ({"ledger": [posting["ledger"][0] | {"agent": 0}, *posting["ledger"][1:]]},
             b"amount or agent"),
        ):
            with self.subTest(reason=reason):
                mutated = self.temp / "bad-ledger.json"
                mutated.write_text(json.dumps(posting | fields), encoding="utf-8")
                failed = self.invoke(mutated, target)
                self.assertNotEqual(failed.returncode, 0)
                self.assertIn(reason, failed.stderr)
                self.assertFalse(target.exists())

        # Independent native proof framing also refuses a forged posting code,
        # even when this test does not send the matching Python-side row.
        spec = importlib.util.spec_from_file_location("legacy_import", SCRIPT)
        frontend = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(frontend)
        proof = frontend.paired_cash_frame(posting, frontend.projection(posting))
        self.assertEqual(proof[:8], b"SMEV3D02")
        proof[-1] = 7
        rejected = call(self.engine, "seed-paired-cash", target, input=proof)
        self.assertNotEqual(rejected.returncode, 0)
        self.assertIn(b"unreconciled paired legacy ledger", rejected.stderr)
        self.assertFalse(target.exists())

    def test_unsupported_fiscal_lifecycle_work_receipts_and_unowned_debt_refuse(self):
        base = json.loads(self.source.read_bytes())
        target = self.temp / "not-created"
        wrong_layout = self.invoke(self.source, target, "v0.4.126-central")
        self.assertEqual(wrong_layout.returncode, 2)
        self.assertFalse(target.exists())
        for fields, reason in (
            ({"treasury": 1}, b"nonzero historical treasury"),
            ({"sales": 1}, b"global sales do not reconcile"),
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
