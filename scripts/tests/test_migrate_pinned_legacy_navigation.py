"""Public and private-reference acceptance of a single navigation publication."""
import hashlib
import json
import os
from pathlib import Path
import runpy
import shutil
import stat
import subprocess
import sys
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
SCRIPTS = HERE.parent
SCRIPT = SCRIPTS / "migrate-pinned-legacy-navigation.py"
NODE = shutil.which("node")


def invoke(*args, cwd=None):
    return subprocess.run(args, cwd=cwd, capture_output=True, check=False, timeout=30)


def pin(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def fixture():
    doc = runpy.run_path(str(HERE / "test_migrate_pinned_neutral_admission.py"))["fixture"]()
    doc.update(seed=73, tickCount=3, paused=False, speed=2, weather="nuageux", closedRoads=[1])
    doc["arrays"]["agentIds"] = [1, 2, 3]
    doc["arrays"]["goalX"] = [832, 832, 832]
    doc["arrays"]["goalY"] = [853, 853, 852]
    return doc


def project(path, *args, trusted=None):
    return invoke(sys.executable, SCRIPT, path, "--known-layout", "v0.4.126-base",
                  "--source-sha256", trusted or pin(path), *args)


class NavigationProjection(unittest.TestCase):
    def test_base_navigation_projection_refuses_ambiguous_routes_and_profiles(self):
        with tempfile.TemporaryDirectory() as work:
            source = Path(work) / "frozen.json"
            doc = fixture()
            source.write_text(json.dumps(doc))
            positive = project(source)
            self.assertEqual(positive.returncode, 0, positive.stderr)
            self.assertIn(b"cut\tbase\t3\t73\t28801\t3\t0\t2\tnuageux", positive.stdout)
            self.assertIn(b"closed\t0\t1\nlimit\tmarket\t1\n", positive.stdout)
            self.assertIn(b"wait\tmarket\t2\t28800\t28800\nwait\tmarket\t1\t28800.5\t28801\n", positive.stdout)
            for changed in (
                {"speed": 0.25}, {"speed": True}, {"centralSuspended": True},
                {"activeMod": {"name": "unknown"}}, {"extraMarketAccounts": [{}]},
                {"closedRoads": [1, 1]}, {"closedRoads": [2]},
                {"arrays": doc["arrays"] | {"routeCount": [13, 0, 0]}},
                {"arrays": doc["arrays"] | {"agentIds": [1, 3, 3]}},
                {"commandReceipts": [["sensitive-command-001", "f" * 64, {"ok": True}]]},
            ):
                source.write_text(json.dumps(doc | changed))
                denied = project(source)
                self.assertEqual((denied.returncode, denied.stdout), (2, b""))
                self.assertNotIn(source.name.encode(), denied.stderr)
            self.assertEqual(project(source, trusted="0" * 64).returncode, 2)


@unittest.skipUnless(sys.platform.startswith("linux") and os.environ.get("SIMUMONDE_HISTORICAL_NAVIGATION_BIN"),
                     "actual standalone native Linux navigation binary required")
class NativeNavigationHandoff(unittest.TestCase):
    def binary(self):
        return Path(os.environ["SIMUMONDE_HISTORICAL_NAVIGATION_BIN"]).resolve()

    def published(self, source, destination):
        binary = self.binary()
        return project(source, "--publish", destination, "--native-bin", binary, "--native-sha256", pin(binary))

    def test_native_navigation_publishes_all_or_none_and_stays_receipted(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, native = folder / "frozen.json", folder / "navigation.bin"
            doc = fixture()
            # A syntactically valid projection can still fail receiving
            # validation: slot zero is already inside the queued rectangle.
            bad = doc | {"admissionWaiting": [["market", [[0, 28800]]]]}
            source.write_text(json.dumps(bad))
            self.assertEqual(project(source).returncode, 0)
            refused = self.published(source, native)
            self.assertEqual((refused.returncode, refused.stdout), (2, b""))
            self.assertEqual(set(folder.iterdir()), {source})
            source.write_text(json.dumps(doc))
            original = source.read_bytes()
            result = self.published(source, native)
            self.assertEqual(result.returncode, 0, result.stderr)
            before = native.read_bytes()
            self.assertEqual(stat.S_IMODE(native.stat().st_mode), 0o600)
            self.assertEqual(invoke(self.binary(), "status", native).stdout, result.stdout)
            self.assertEqual(self.published(source, native).returncode, 2)
            self.assertEqual(native.read_bytes(), before)
            first = invoke(self.binary(), "advance", native, "historical-cut-001", "100")
            self.assertEqual(first.returncode, 0, first.stderr)
            self.assertIn(b"receipt\tapplied\t4\t1\n", first.stdout)
            advanced = native.read_bytes()
            self.assertNotEqual(advanced, before)
            replay = invoke(self.binary(), "advance", native, "historical-cut-001", "100")
            self.assertEqual(replay.returncode, 0, replay.stderr)
            self.assertIn(b"receipt\treplayed\t4\t1\n", replay.stdout)
            self.assertEqual(native.read_bytes(), advanced)
            backup = folder / "backup.bin"
            copied = invoke(self.binary(), "backup", native, backup)
            self.assertEqual(copied.returncode, 0, copied.stderr)
            self.assertEqual(backup.read_bytes(), advanced)
            self.assertNotEqual(invoke(self.binary(), "backup", native, backup).returncode, 0)
            retry = invoke(self.binary(), "advance", backup, "historical-cut-001", "100")
            self.assertEqual(retry.returncode, 0, retry.stderr)
            self.assertIn(b"receipt\treplayed\t4\t1\n", retry.stdout)
            self.assertEqual(backup.read_bytes(), advanced)
            another = invoke(self.binary(), "advance", backup, "historical-cut-002", "100")
            self.assertEqual(another.returncode, 0, another.stderr)
            self.assertNotEqual(backup.read_bytes(), advanced)
            self.assertEqual(native.read_bytes(), advanced)
            self.assertEqual(source.read_bytes(), original)

    @unittest.skipUnless(NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private archive required")
    def test_archived_v3_route_closure_and_wait_survive_one_native_cut(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            support = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))
            ref = support["extract_reference"](Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), folder)
            made = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World,PLACES} from './src/core.mjs';
                import {Occupancy} from './src/occupancy.mjs';
                import {openPersistence} from './outils/persistence.mjs';
                const w=new World(4,73);
                const venue=PLACES.find(v=>v.id==='market');
                const inside=[venue.x+1,venue.y+1], outside=[venue.x-1,venue.y+1];
                [w.x[0],w.y[0]]=inside;
                [w.x[1],w.y[1]]=outside;
                [w.x[2],w.y[2]]=[700,0];
                w.setRoadClosed(0,1,true);
                w._setDestination(2,1600,1030);
                assert.ok(w.routeCount[2]>1 && w.routeCount[2]<13);
                w.setBuildingCapacity('market',1);
                const o=w._occupancy=new Occupancy(w.occupancyPlaces());
                o.moved(...outside,...inside);
                w._setDestination(1,...inside);
                w.speed=2; w.paused=false; w.weather='nuageux'; w.tickCount=9; w.time=28802;
                const disk=await openPersistence('base.json',{compactAfter:32});
                await disk.save(w.serialize());
                assert.equal(o.admit(1,...outside,...inside,w.time-1),false);
                const saved=w.serialize();
                assert.deepEqual(World.deserialize(saved).serialize().admissionWaiting,
                                 [['market',[[1,28801]]]]);
                await disk.save(saved);
                await writeFile('bare.json',JSON.stringify(saved));
                console.log(JSON.stringify([...w.routeNodes.slice(24,36)]));
            """, cwd=ref)
            self.assertEqual(made.returncode, 0, made.stderr)
            expected_route = json.loads(made.stdout)
            base, journal, bare = [ref / name for name in ("base.json", "base.json.journal", "bare.json")]
            audit = invoke(sys.executable, SCRIPTS / "audit-legacy-capture.py", base,
                           "--legacy-journal", journal, "--expect-materialized", bare, "--emit-audit-pins")
            self.assertEqual(audit.returncode, 0, audit.stderr or audit.stdout)
            verified = json.loads(audit.stdout)
            self.assertTrue(verified["expected_bytes_matched"])
            pins = folder / "trusted-cut.json"
            pins.write_text(json.dumps(verified["pins"]))
            originals = {path: path.read_bytes() for path in (base, journal, bare, pins)}
            paired, control = folder / "paired.bin", folder / "control.bin"
            binary = self.binary()
            result = invoke(sys.executable, SCRIPT, base, "--known-layout", "v0.4.126-base",
                            "--legacy-journal", journal, "--capture-pins", pins,
                            "--publish", paired, "--native-bin", binary, "--native-sha256", pin(binary))
            bare_result = self.published(bare, control)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(bare_result.returncode, 0, bare_result.stderr)
            self.assertEqual(result.stdout, bare_result.stdout)
            self.assertEqual(paired.read_bytes(), control.read_bytes())
            self.assertIn(b"cut\tbase\t4\t", result.stdout)
            self.assertIn(b"closed\t0\t1\n", result.stdout)
            self.assertIn(b"wait\tmarket\t1\t28801\t28801\n", result.stdout)
            resident = next(row for row in result.stdout.splitlines() if row.startswith(b"resident\t3\t"))
            self.assertEqual(list(map(int, resident.split(b"\t")[-12:])), expected_route)
            for native in (paired, control):
                advanced = invoke(binary, "advance", native, "historical-cut-002", "100")
                self.assertEqual(advanced.returncode, 0, advanced.stderr)
                self.assertIn(b"receipt\tapplied\t10\t1\n", advanced.stdout)
            self.assertEqual(paired.read_bytes(), control.read_bytes())
            self.assertEqual(originals, {path: path.read_bytes() for path in originals})
