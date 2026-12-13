"""Reproduce the exact archival FIFO across native capacity administrations."""

import json
from pathlib import Path
import tempfile
import unittest

from test_historical_capacity_reset import ARCHIVE, BINARY, NODE, PIN, SCRIPTS, invoke, snapshot
from test_migrate_pinned_legacy_navigation import pin, project
import runpy


@unittest.skipUnless(NODE and ARCHIVE and BINARY, "pinned original archive and native owner required")
class HistoricalCapacityFifo(unittest.TestCase):
    def test_archived_case_173_nonmonotone_fifo_survives_native_restarts_and_local_edits(self):
        archive = Path(ARCHIVE).resolve()
        native = Path(BINARY).resolve()
        self.assertEqual(pin(archive), PIN)
        native_pin = pin(native)
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            ref = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))[
                "extract_reference"
            ](archive, folder)
            made = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World,PLACES} from './src/core.mjs';
                import {Occupancy} from './src/occupancy.mjs';
                import {SpatialGrid} from './src/spatial.mjs';
                const w=new World(4), p=PLACES.find(v=>v.id==='market');
                const inside=[p.x+1,p.y+1], outside=[p.x-1,p.y+1];
                w.x.set([inside[0],outside[0],outside[0]-5,outside[0]]);
                w.y.fill(inside[1]);
                w.goalX.set(w.x); w.goalY.set(w.y); w.state.fill(0);
                for(const id of [3,1]) {
                    w.goalX[id]=inside[0]; w.goalY[id]=inside[1]; w.state[id]=1;
                }
                w.lastUpdate.fill(w.time); w.nextDecision.fill(w.time+1000);
                w.routeCount.fill(0); w.routeCursor.fill(0); w.routeNodes.fill(0);
                w.setBuildingCapacity('market',1);
                const o=w._occupancy=new Occupancy(w.occupancyPlaces());
                const grid=new SpatialGrid(2400,1600,4);
                grid.rebuild(w.x,w.y); o.rebuild(grid,w.x,w.y);
                for(const id of [3,1]) assert.equal(o.admit(id,...outside,...inside,w.time),false);
                const source=w.serialize();
                assert.deepEqual(source.admissionWaiting,[['market',[[3,w.time],[1,w.time]]]]);
                const view=w=>({
                    waits:w.serialize().admissionWaiting,
                    caps:Object.fromEntries(w.buildingOccupancy()
                        .filter(v=>v.id==='market'||v.id==='clinic')
                        .map(v=>[v.id,[v.occupants,v.capacity,v.overCapacity]])),
                    tick:w.tickCount, time:w.time,
                });
                const reopen=w=>World.deserialize(JSON.parse(JSON.stringify(w.serialize())));
                const r=World.deserialize(JSON.parse(JSON.stringify(source)));
                const states=[view(r)];
                r.setBuildingCapacity('clinic',0); states.push(view(reopen(r)));
                r.setBuildingCapacity('market',2); states.push(view(reopen(r)));
                r.setBuildingCapacity('market',0); states.push(view(reopen(r)));
                assert.deepEqual(states.slice(0,3).map(v=>v.waits),Array(3).fill(source.admissionWaiting));
                assert.deepEqual(states[3].waits,[]);
                const noQueue={...source}; delete noQueue.admissionWaiting;
                const without=view(World.deserialize(noQueue));
                assert.deepEqual(without.waits,[]);
                await writeFile('fifo-captured.json',JSON.stringify(source),{flag:'wx'});
                await writeFile('fifo-field-absent.json',JSON.stringify(noQueue),{flag:'wx'});
                const withdrawn=World.deserialize(source);
                withdrawn._occupancy.cancel(3);
                const afterWithdrawal=view(reopen(withdrawn));
                assert.deepEqual(afterWithdrawal.waits,[['market',[[1,w.time]]]]);
                console.log(JSON.stringify({states,without,afterWithdrawal}));
            """, cwd=ref)
            self.assertEqual((made.returncode, made.stderr), (0, b""))
            expected = json.loads(made.stdout)
            original = invoke(
                NODE, "--test", "--test-reporter=tap", "--test-name-pattern",
                "admission queues preserve insertion order across JSON restoration",
                "tests/occupancy.test.mjs", cwd=ref,
            )
            self.assertEqual((original.returncode, original.stderr), (0, b""))
            self.assertIn(b"# pass 1\n", original.stdout)
            self.assertIn(b"# skipped 0\n", original.stdout)
            captured, absent = ref / "fifo-captured.json", ref / "fifo-field-absent.json"
            original_bytes = {p: snapshot(p) for p in (captured, absent)}
            saved, no_queue = folder / "fifo.bin", folder / "absent.bin"
            withdrawal = folder / "withdrawal.bin"
            for source, target in ((captured, saved), (absent, no_queue), (captured, withdrawal)):
                placed = project(source, "--publish", target, "--native-bin", native,
                                 "--native-sha256", native_pin)
                self.assertEqual((placed.returncode, placed.stderr), (0, b""))

            def command(*args):
                child = invoke(native, *args)
                self.assertEqual((child.returncode, child.stderr), (0, b""), args)
                return child.stdout.decode().splitlines()

            def observed(path, archived):
                unchanged = snapshot(path)
                status = command("status", path)
                waits = [row.split("\t")[1:] for row in status if row.startswith("wait\t")]
                # The status snapshot preserves zero-indexed queue slots.
                expected_waits = [(venue, index, moment, moment)
                                  for venue, queue in archived["waits"] for index, moment in queue]
                self.assertEqual([(venue, int(i), float(first), float(last))
                                  for venue, i, first, last in waits], expected_waits)
                report = command("admission-report", "base", path, "0")
                tick, time = report[1].split("\t")[1:3]
                self.assertEqual((int(tick), float(time)), (archived["tick"], archived["time"]))
                caps = {cells[1]: list(map(int, cells[2:5]))
                        for cells in (line.split("\t") for line in report[2:])
                        if cells[1] in archived["caps"]}
                self.assertEqual(caps, archived["caps"])
                self.assertEqual(snapshot(path), unchanged)

            observed(no_queue, expected["without"])
            observed(saved, expected["states"][0])
            for i, (place, limit) in enumerate((("clinic", "0"), ("market", "2"), ("market", "0")), 1):
                receipt = json.loads(command("admission-capacity", "base", saved,
                                             f"fifo-archived-case-173-{i}", place, limit)[0])
                self.assertEqual(receipt["outcome"], "applied")
                observed(saved, expected["states"][i])
            baseline = command("status", withdrawal)
            start = snapshot(withdrawal)
            historical = expected["states"][0]
            args = ("market", "4", str(historical["time"]), str(historical["tick"]))
            key = "archive-fifo-withdraw-4"
            for wrong in (
                ("clinic", *args[1:]),
                (args[0], args[1], str(historical["time"] - 1), args[-1]),
                (*args[:-1], str(historical["tick"] + 1)),
            ):
                refuse = invoke(native, "admission-wait-withdraw", "base", withdrawal, key, *wrong)
                self.assertNotEqual(refuse.returncode, 0)
                self.assertEqual(refuse.stdout, b"")
                self.assertEqual(snapshot(withdrawal), start)
            denied = json.loads(command("admission-wait-withdraw-check", "base", withdrawal,
                                        key, *args)[0])
            self.assertEqual(denied["outcome"], "unknown-or-evicted")
            applied = json.loads(command("admission-wait-withdraw", "base", withdrawal, key, *args)[0])
            self.assertEqual(applied["outcome"], "applied")
            self.assertEqual(applied["resident"], 4)
            self.assertEqual(applied["first"], historical["time"])
            stored = snapshot(withdrawal)
            self.assertNotEqual(stored, start)
            self.assertEqual([x for x in command("status", withdrawal) if not x.startswith("wait\t")],
                             [x for x in baseline if not x.startswith("wait\t")])
            observed(withdrawal, expected["afterWithdrawal"])
            for verb, outcome in (("admission-wait-withdraw-check", "matched"),
                                  ("admission-wait-withdraw", "replayed")):
                self.assertEqual(json.loads(command(verb, "base", withdrawal, key, *args)[0])["outcome"],
                                 outcome)
                self.assertEqual(snapshot(withdrawal), stored)
            mismatch = json.loads(command("admission-wait-withdraw-check", "base", withdrawal,
                                          key, args[0], "2", *args[2:])[0])
            self.assertEqual(mismatch["outcome"], "conflict")
            self.assertEqual(snapshot(withdrawal), stored)
            self.assertEqual({p: snapshot(p) for p in original_bytes}, original_bytes)
