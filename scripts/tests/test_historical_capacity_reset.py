"""Compare the explicitly scoped native capacity reset with a pinned legacy save."""

import hashlib
import json
import os
from pathlib import Path
import runpy
import shutil
import struct
import subprocess
import sys
import tempfile
import unittest

ARCHIVE = os.environ.get("SIMUMONDE_REFERENCE_ZIP")
BINARY = os.environ.get("SIMUMONDE_HISTORICAL_NAVIGATION_BIN")
NODE = shutil.which("node")
SCRIPTS = Path(__file__).resolve().parents[1]
PIN = "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab"


def invoke(*args, cwd=None):
    return subprocess.run(args, cwd=cwd, capture_output=True, check=False, timeout=30)


def snapshot(path):
    return path.read_bytes(), path.stat().st_mtime_ns


@unittest.skipUnless(sys.platform.startswith("linux") and ARCHIVE and BINARY and NODE,
                     "pinned original archive and isolated Linux navigation binary required")
class HistoricalCapacityReset(unittest.TestCase):
    def test_explicit_reset_reopens_original_capacity_and_never_reapplies_the_old_receipt(self):
        archive = Path(ARCHIVE).resolve()
        native_bin = Path(BINARY).resolve()
        self.assertEqual(hashlib.sha256(archive.read_bytes()).hexdigest(), PIN)
        binary_digest = hashlib.sha256(native_bin.read_bytes()).hexdigest()
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            ref = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))[
                "extract_reference"
            ](archive, folder)
            made = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World,PLACES} from './src/core.mjs';
                const p=PLACES.find(v=>v.id==='market'), w=new World(3);
                const x=p.x, y=p.y+20;
                w.playerX=x; w.playerY=y; w.speed=8;
                w.jobs.fill(0); w.employer.fill(0); w.activity.fill(0);
                w.health.fill(100); w.energy.fill(100); w.hunger.fill(0);
                w.x.set([x-1,x+2,x+8]); w.y.set([y,y+20,y+35]);
                w.goalX.set(w.x); w.goalY.set(w.y); w.state.fill(0);
                w.lastUpdate.fill(w.time); w.nextDecision.fill(w.time+1000);
                w.routeCount.fill(0); w.routeCursor.fill(0); w.routeNodes.fill(0);
                w.setBuildingCapacity('market',0);
                const frozen=w.serialize();
                const exit=[x-2,y+20], enter=[x+12,y];
                const observation=v=>{
                    const {occupants,capacity,overCapacity}=v.buildingOccupancy()
                        .find(place=>place.id==='market');
                    return {
                        tick:v.tickCount, time:v.time, capacity:[occupants,capacity,overCapacity],
                        positions:[...v.x.slice(0,3)].map((q,i)=>[q,v.y[i]]),
                        enter:v._occupancy.allows(v.x[0],v.y[0],...enter),
                        exit:v._occupancy.allows(v.x[1],v.y[1],...exit),
                        overrides:v.capacityOverrides.size,
                    };
                };
                const closed=observation(World.deserialize(frozen));
                assert.deepEqual(closed.capacity,[2,0,2]);
                assert.equal(closed.enter,false); assert.equal(closed.exit,true);
                const r=World.deserialize(frozen); r.setBuildingCapacity('market',null);
                const reset=observation(World.deserialize(r.serialize()));
                const absent={...frozen}; delete absent.capacityOverrides;
                assert.deepEqual(observation(World.deserialize(absent)),reset);
                assert.deepEqual(reset.capacity,[2,5700,0]);
                assert.equal(reset.enter,true); assert.equal(reset.exit,true);
                await writeFile('capacity-closed.json',JSON.stringify(frozen),{flag:'wx'});
                await writeFile('capacity-implicit.json',JSON.stringify(absent),{flag:'wx'});
                const variants=[[['market',-1]],[['market',1.5]],[['market','2']],
                    [['market',4294967296]],[['market',null]],[['park',0]],
                    [['market',0],['market',1]]];
                for(const [i,capacityOverrides] of variants.entries()){
                    const invalid={...frozen,capacityOverrides};
                    assert.throws(()=>World.deserialize(invalid));
                    await writeFile('capacity-invalid-'+i+'.json',JSON.stringify(invalid),{flag:'wx'});
                }
                // The original dynamic-capacity case starts with all
                // three occupants already inside the market.
                const packed=World.deserialize(frozen);
                packed.x.set([x+1,x+2,x+8]);
                packed.goalX.set(packed.x);
                packed.setBuildingCapacity('market',0);
                const packedSave=packed.serialize();
                const packedClosed=observation(World.deserialize(packedSave));
                assert.deepEqual(packedClosed.capacity,[3,0,3]);
                assert.equal(packedClosed.exit,true);
                const packedReset=World.deserialize(packedSave);
                packedReset.setBuildingCapacity('market',null);
                const packedDefault=observation(World.deserialize(packedReset.serialize()));
                assert.deepEqual(packedDefault.capacity,[3,5700,0]);
                assert.deepEqual(packedClosed.positions,packedDefault.positions);
                await writeFile('capacity-packed.json',JSON.stringify(packedSave),{flag:'wx'});
                const walking=World.deserialize(frozen), trace=[observation(walking)];
                [walking.goalX[0],walking.goalY[0]]=enter;
                [walking.goalX[1],walking.goalY[1]]=exit;
                walking.state.set([1,1,0]);
                for(let i=0;i<3;i++){walking.step(0.1);trace.push(observation(walking));}
                assert.ok(trace.slice(1).some(row=>row.positions[1][0]<x));
                assert.ok(trace.every(row=>row.positions[0][0]===x-1 && row.capacity[1]===0));
                console.log(JSON.stringify({
                    closed,reset,packedClosed,packedDefault,enter,exit,trace,invalid:variants.length,
                }));
            """, cwd=ref)
            self.assertEqual((made.returncode, made.stderr), (0, b""))
            expected = json.loads(made.stdout)
            original = invoke(
                NODE, "--test", "--test-reporter=tap", "--test-name-pattern",
                "zero capacity closes admission|dynamic capacity persists|invalid dynamic capacities",
                "tests/occupancy.test.mjs", cwd=ref,
            )
            self.assertEqual((original.returncode, original.stderr), (0, b""))
            self.assertIn(b"# pass 3\n", original.stdout)
            self.assertIn(b"# skipped 0\n", original.stdout)

            def publish(source, destination):
                return invoke(
                    sys.executable, SCRIPTS / "migrate-pinned-legacy-navigation.py", source,
                    "--known-layout", "v0.4.126-base", "--source-sha256",
                    hashlib.sha256(source.read_bytes()).hexdigest(), "--publish", destination,
                    "--native-bin", native_bin, "--native-sha256", binary_digest,
                )

            def command(*args):
                result = invoke(native_bin, *args)
                self.assertEqual((result.returncode, result.stderr), (0, b""), args)
                return result.stdout

            def check(source, ref_state):
                live = snapshot(source)
                status = command("status", source).decode().splitlines()
                frontier = status[1].split("\t")
                positions = [
                    [struct.pack(">f", float(v)) for v in x.split("\t")[2:4]]
                    for x in status if x.startswith("resident\t")
                ]
                self.assertEqual((int(frontier[5]), float(frontier[4])),
                                 (ref_state["tick"], ref_state["time"]))
                self.assertEqual(positions,
                                 [[struct.pack(">f", v) for v in row] for row in ref_state["positions"]])
                overrides = [x for x in status if x.startswith("limit\tmarket\t")]
                self.assertEqual(len(overrides), ref_state["overrides"])
                report = command("admission-report", "base", source, "0").decode().splitlines()
                self.assertEqual(
                    next(list(map(int, row.split("\t")[2:5]))
                         for row in report if row.startswith("place\tmarket\t")),
                    ref_state["capacity"],
                )
                for resident, operation in ((1, "enter"), (2, "exit")):
                    view = command("admission-preview", "base", source, str(resident),
                                   *map(str, expected[operation]))
                    is_clear = view.splitlines()[1].endswith(b"\tclear")
                    self.assertEqual(is_clear, ref_state[operation])
                    if not is_clear:
                        self.assertIn(b"gate\tmarket\tclosed\n", view)
                self.assertEqual(snapshot(source), live)

            closed, implicit = folder / "closed.bin", folder / "implicit.bin"
            archived_closed, archived_implicit = ref / "capacity-closed.json", ref / "capacity-implicit.json"
            original_bytes = {p: snapshot(p) for p in (archived_closed, archived_implicit)}
            for source, target in ((archived_closed, closed), (archived_implicit, implicit)):
                placed = publish(source, target)
                self.assertEqual((placed.returncode, placed.stderr), (0, b""))
            check(closed, expected["closed"])
            check(implicit, expected["reset"])
            tick = expected["closed"]["tick"]

            packed_source = ref / "capacity-packed.json"
            packed = folder / "packed.bin"
            packed_before = snapshot(packed_source)
            placed = publish(packed_source, packed)
            self.assertEqual((placed.returncode, placed.stderr), (0, b""))
            check(packed, expected["packedClosed"])
            reset_packed = json.loads(command("admission-capacity-reset", "base", packed,
                                              "packed-reset-2153", "market", str(tick)))
            self.assertEqual((reset_packed["outcome"], reset_packed["default_limit"]),
                             ("applied", 5700))
            check(packed, expected["packedDefault"])
            self.assertEqual(snapshot(packed_source), packed_before)

            walking = folder / "walking-while-closed.bin"
            placed = publish(archived_closed, walking)
            self.assertEqual((placed.returncode, placed.stderr), (0, b""))
            for resident, operation in ((1, "enter"), (2, "exit")):
                edit = json.loads(command("set-destination", "base", walking,
                                          "walking-capacity-2152-" + operation, str(resident),
                                          *map(str, expected[operation]), str(tick)))
                self.assertEqual(edit["outcome"], "applied")
            for index, frame in enumerate(expected["trace"]):
                if index:
                    command("advance", walking, f"walking-frontier-{index}", "100")
                check(walking, frame)
            reset = ("admission-capacity-reset", "base", closed, "restore-default-2152", "market")
            initial = snapshot(closed)
            stale = invoke(native_bin, *reset, str(tick + 1))
            self.assertNotEqual(stale.returncode, 0)
            self.assertFalse(stale.stdout)
            self.assertEqual(snapshot(closed), initial)
            applied = json.loads(command(*reset, str(tick)))
            self.assertEqual((applied["outcome"], applied["default_limit"], applied["world_tick"]),
                             ("applied", 5700, tick))
            check(closed, expected["reset"])
            original_reset = snapshot(closed)
            conflicting = invoke(native_bin, "admission-capacity", "base", closed,
                                 "restore-default-2152", "market", "5700")
            self.assertNotEqual(conflicting.returncode, 0)
            self.assertFalse(conflicting.stdout)
            self.assertEqual(snapshot(closed), original_reset)
            command("admission-capacity", "base", closed, "close-again-2152", "market", "0")
            later = snapshot(closed)
            self.assertEqual(json.loads(command(*reset, str(tick))), applied | {"outcome": "replayed"})
            self.assertEqual(snapshot(closed), later)
            check(closed, expected["closed"])

            lookup = ("admission-capacity-reset-check", "base", closed)
            observed = json.loads(command(*lookup, "restore-default-2152", "market", str(tick)))
            self.assertEqual(observed, {
                "scope": "historical-navigation-capacity-reset-check-v1", "outcome": "matched",
                "place": "market", "recorded_tick": tick, "default_limit": 5700,
                "current_tick": tick, "current_limit": 0,
            })
            conflict = json.loads(command(*lookup, "restore-default-2152", "market", str(tick + 1)))
            self.assertEqual(conflict["outcome"], "conflict")
            absent = json.loads(command(*lookup, "unknown-reset-key-2152", "market", str(tick)))
            self.assertEqual(absent["outcome"], "unknown-or-evicted")
            self.assertEqual(snapshot(closed), later)

            uncertain = folder / "closed-with-uncertain-reply.bin"
            placed = publish(archived_closed, uncertain)
            self.assertEqual((placed.returncode, placed.stderr), (0, b""))
            read_fd, write_fd = os.pipe()
            os.close(read_fd)  # No reader exists before spawn; the reply cannot be delivered.
            try:
                interrupted = subprocess.run(
                    [native_bin, "admission-capacity-reset", "base", uncertain,
                     "uncertain-reset-2152", "market", str(tick)],
                    stdout=write_fd, stderr=subprocess.PIPE, check=False, timeout=30,
                )
            finally:
                os.close(write_fd)
            self.assertNotEqual(interrupted.returncode, 0)
            published = snapshot(uncertain)
            confirmed = json.loads(command("admission-capacity-reset-check", "base", uncertain,
                                           "uncertain-reset-2152", "market", str(tick)))
            self.assertEqual(confirmed, observed | {"current_limit": 5700})
            self.assertEqual(snapshot(uncertain), published)
            check(uncertain, expected["reset"])

            unused = folder / "absent.bin"
            for index in range(expected["invalid"]):
                source = ref / f"capacity-invalid-{index}.json"
                initial = snapshot(source)
                for target in (closed, unused):
                    rejected = publish(source, target)
                    self.assertNotEqual(rejected.returncode, 0)
                    self.assertFalse(rejected.stdout)
                    self.assertEqual(snapshot(closed), later)
                    self.assertFalse(unused.exists())
                    self.assertEqual(snapshot(source), initial)
            for place, limit in [("market", "-1"), ("market", "1.5"), ("market", "NaN"),
                                 ("market", "Infinity"), ("market", "4294967296"), ("park", "0")]:
                rejected = invoke(native_bin, "admission-capacity", "base", closed,
                                  "bad-limit-2152", place, limit)
                self.assertNotEqual(rejected.returncode, 0)
                self.assertFalse(rejected.stdout)
                self.assertEqual(snapshot(closed), later)
            missing = invoke(native_bin, "admission-capacity", "base", closed,
                             "missing-limit-2153", "market")
            self.assertNotEqual(missing.returncode, 0)
            self.assertFalse(missing.stdout)
            self.assertEqual(snapshot(closed), later)
            self.assertFalse(unused.exists())
            self.assertEqual({p: snapshot(p) for p in original_bytes}, original_bytes)
