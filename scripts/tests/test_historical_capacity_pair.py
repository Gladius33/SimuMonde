"""Two saved venue limits belong to one receipted navigation publication."""
import json
import os
from pathlib import Path
import runpy
import subprocess
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
TOOLS = runpy.run_path(str(HERE / "test_migrate_pinned_legacy_navigation.py"))
NODE, invoke, project, pin = (TOOLS[k] for k in ("NODE", "invoke", "project", "pin"))
ARCHIVE = os.environ.get("SIMUMONDE_REFERENCE_ZIP")
BINARY = os.environ.get("SIMUMONDE_HISTORICAL_NAVIGATION_BIN")


@unittest.skipUnless(NODE and ARCHIVE and BINARY, "pinned historical archive and native owner required")
class HistoricalCapacityPair(unittest.TestCase):
    def test_exact_paired_capacity_change_has_one_snapshot_and_one_receipt(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            archive = Path(ARCHIVE)
            self.assertEqual(pin(archive), "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
            ref = runpy.run_path(str(HERE.parent / "verify-reference-browser.py"))["extract_reference"](archive, folder)
            made = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World,PLACES} from './src/core.mjs';
                import {Occupancy} from './src/occupancy.mjs';
                import {SpatialGrid} from './src/spatial.mjs';
                const world = new World(4);
                const names = ['market','clinic'];
                for (const [i,name] of names.entries()) {
                    const p = PLACES.find(v=>v.id===name);
                    world.x.set([p.x+2,p.x-1],i*2);
                    world.y.set([p.y+10,p.y+10],i*2);
                    world.setBuildingCapacity(name,1);
                }
                world.goalX.set(world.x); world.goalY.set(world.y);
                world.nextDecision.fill(world.time+1000);
                world.routeNodes.fill(0);world.routeCount.fill(0);world.routeCursor.fill(0);
                const grid = new SpatialGrid(2400,1600,4);
                grid.rebuild(world.x,world.y);
                const o = world._occupancy = new Occupancy(world.occupancyPlaces());
                o.rebuild(grid,world.x,world.y);
                for (const [i,name] of names.entries()) {
                    const p = PLACES.find(v=>v.id===name);
                    assert.equal(o.admit(i*2+1,p.x-1,p.y+10,p.x+2,p.y+10,world.time),false);
                }
                const seed=world.serialize();
                assert.equal(seed.admissionWaiting.length,2);
                await writeFile('capacity-pair.json',JSON.stringify(seed),{flag:'wx'});
                const next=World.deserialize(seed);
                next.setBuildingCapacity('market',0);
                next.setBuildingCapacity('clinic',2);
                const loads=Object.fromEntries(next.buildingOccupancy().filter(x=>names.includes(x.id))
                    .map(x=>[x.id,[x.occupants,x.capacity,x.overCapacity]]));
                const waits=Object.fromEntries(next.admissionDiagnostics(0).map(x=>[x.id,x.waiting]));
                assert.equal(waits.clinic,1);
                assert.equal(waits.market,0);
                console.log(JSON.stringify({loads,waits,tick:next.tickCount,time:next.time}));
            """, cwd=ref)
            self.assertEqual((made.returncode, made.stderr), (0, b""))
            expected = json.loads(made.stdout)
            source, native = ref / "capacity-pair.json", folder / "one-pair.bin"
            immutable_source = source.read_bytes(), source.stat().st_mtime_ns
            result = project(source, "--publish", native, "--native-bin", BINARY,
                             "--native-sha256", pin(Path(BINARY)))
            self.assertEqual((result.returncode, result.stderr), (0, b""))
            frozen = native.read_bytes()
            def read(*args):
                result = invoke(BINARY, *args)
                self.assertEqual((result.returncode, result.stderr), (0, b""), args)
                return result.stdout
            def reject(*args):
                result = invoke(BINARY, *args)
                self.assertEqual((result.returncode, result.stdout), (1, b""), args)
            lost = folder / "lost-response.bin"
            read("backup", native, lost)
            key = "pair-with-lost-response"
            write = ("admission-capacity-pair", "base", lost, key)
            inspect = ("admission-capacity-pair-check", "base", lost, key)
            body = ("0", "market", "0", "clinic", "2")
            self.assertEqual(json.loads(read(*inspect, *body))["outcome"], "unknown-or-evicted")
            self.assertEqual(lost.read_bytes(), frozen)
            rd, wr = os.pipe()
            os.close(rd)
            try:
                # Close the reader of the CLI acknowledgement after setting
                # up the file owner. No command retry or fsync claim.
                interrupted = subprocess.run([BINARY, *write, *body], stdout=wr,
                                             stderr=subprocess.PIPE, timeout=30)
            finally:
                os.close(wr)
            self.assertNotEqual(interrupted.returncode, 0)
            saved_without_ack = lost.read_bytes(), lost.stat().st_mtime_ns
            self.assertNotEqual(saved_without_ack[0], frozen)
            observed = json.loads(read(*inspect, "0", "clinic", "2", "market", "0"))
            self.assertEqual(observed, {
                "scope": "historical-navigation-capacity-pair-check-v1",
                "outcome": "matched", "recorded_tick": 0, "current_tick": 0,
                "recorded_places": observed["current_places"], "current_places": observed["current_places"],
            })
            self.assertEqual(dict(observed["recorded_places"]), {"clinic": 2, "market": 0})
            self.assertEqual(json.loads(read(*inspect, "0", "market", "0", "clinic", "3"))["outcome"],
                             "conflict")
            self.assertEqual((lost.read_bytes(), lost.stat().st_mtime_ns), saved_without_ack)
            stage = folder / ".simumonde-stage-42-0"
            stage.write_bytes(saved_without_ack[0])
            reject("admission-capacity-pair-check", "base", stage, key, *body)
            self.assertEqual(stage.read_bytes(), saved_without_ack[0])
            read("admission-capacity", "base", lost, "another-clinic-control", "clinic", "3")
            read("advance", lost, "following-native-tick", "100")
            latest = lost.read_bytes(), lost.stat().st_mtime_ns
            after = json.loads(read(*inspect, *body))
            self.assertEqual(after["recorded_tick"], 0)
            self.assertEqual(after["current_tick"], 1)
            self.assertEqual(after["recorded_places"], observed["recorded_places"])
            self.assertEqual(dict(after["current_places"]), {"clinic": 3, "market": 0})
            self.assertEqual((lost.read_bytes(), lost.stat().st_mtime_ns), latest)

            prefix = ("admission-capacity-pair", "base", native, "archived-two-caps-01")
            for bad in (("1", "market", "0", "clinic", "2"),
                        ("0", "market", "0", "market", "2"),
                        ("0", "market", "0", "unknown", "2"),
                        ("0", "market", "0", "clinic", "2.5"),
                        ("0", "market", "0", "clinic", "2", "extra")):
                reject(*prefix, *bad)
                self.assertEqual(native.read_bytes(), frozen)
            result = json.loads(read(*prefix, "0", "market", "0", "clinic", "2"))
            self.assertEqual((result["outcome"], result["world_tick"]), ("applied", expected["tick"]))
            self.assertEqual(dict(result["places"]), {"market": 0, "clinic": 2})
            committed = native.read_bytes()
            self.assertNotEqual(committed, frozen)
            report = read("admission-report", "base", native, "0").decode().splitlines()
            self.assertEqual(report[1].split("\t")[:3], ["frontier", str(expected["tick"]), str(expected["time"])])
            for row in (r.split("\t") for r in report[2:]):
                name = row[1]
                if name in expected["loads"]:
                    self.assertEqual(list(map(int, row[2:6])),
                                     expected["loads"][name] + [expected["waits"].get(name, 0)])
            replayed = json.loads(read(*prefix, "0", "clinic", "2", "market", "0"))
            self.assertEqual(replayed, dict(result, outcome="replayed"))
            reject(*prefix, "0", "market", "0", "clinic", "3")
            self.assertEqual(native.read_bytes(), committed)
            copy = folder / "backup.bin"
            read("backup", native, copy)
            self.assertEqual(copy.read_bytes(), committed)
            read("advance", native, "native-pair-next-tick", "100")
            after = native.read_bytes()
            self.assertNotEqual(after, committed)
            self.assertEqual(json.loads(read(*prefix, "0", "market", "0", "clinic", "2")), replayed)
            reject("admission-capacity-pair", "base", native, "new-stale-pair-0001",
                   "0", "market", "0", "clinic", "2")
            self.assertEqual(native.read_bytes(), after)
            self.assertEqual((source.read_bytes(), source.stat().st_mtime_ns), immutable_source)
