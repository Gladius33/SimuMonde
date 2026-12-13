"""Reopen the old journal and the completed compacted FIFO in one native owner."""
import hashlib
import json
from pathlib import Path
import runpy
import sys
import tempfile
import unittest

from test_historical_capacity_reset import ARCHIVE, BINARY, NODE, PIN, SCRIPTS, invoke, snapshot
from test_migrate_pinned_legacy_navigation import SCRIPT, pin, project


@unittest.skipUnless(NODE and ARCHIVE and BINARY, "pinned original archive and native owner required")
class HistoricalNavigationAdmissionCompaction(unittest.TestCase):
    def test_exact_case_176_queue_survives_old_journal_and_completed_compaction(self):
        archive = Path(ARCHIVE).resolve()
        native = Path(BINARY).resolve()
        self.assertEqual(pin(archive), PIN)
        native_pin = pin(native)
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            ref = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))["extract_reference"](archive, folder)
            original = invoke(
                NODE, "--test", "--test-reporter=tap", "--test-name-pattern",
                "^nonempty admission queues survive journal replay and compaction$",
                "tests/occupancy.test.mjs", cwd=ref,
            )
            self.assertEqual((original.returncode, original.stderr), (0, b""))
            self.assertIn(b"# pass 1\n", original.stdout)
            self.assertIn(b"# skipped 0\n", original.stdout)

            journal_base, compacted = folder / "journal.json", folder / "compacted.json"
            first_state, second_state = folder / "first-state.json", folder / "second-state.json"
            made = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World,PLACES} from './src/core.mjs';
                import {Occupancy} from './src/occupancy.mjs';
                import {SpatialGrid} from './src/spatial.mjs';
                import {openPersistence} from './outils/persistence.mjs';
                import {lockSave} from './outils/save-lock.mjs';
                const [journalBase,compacted,firstState,secondState]=process.argv.slice(1);
                const w=new World(4);
                const p=PLACES.find(v=>v.id==='market');
                const inside=[p.x+1,p.y+1], outside=[p.x-1,p.y+1];
                w.x.set([inside[0],outside[0],outside[0]-5,outside[0]]);
                w.y.fill(inside[1]);
                w.goalX.set(w.x); w.goalY.set(w.y); w.state.fill(0);
                w.routeCount.fill(0); w.routeCursor.fill(0); w.routeNodes.fill(0);
                w.lastUpdate.fill(w.time); w.nextDecision.fill(w.time+1000);
                w.setBuildingCapacity('market',1);
                const occupancy=w._occupancy=new Occupancy(w.occupancyPlaces());
                const grid=new SpatialGrid(2400,1600,4);
                grid.rebuild(w.x,w.y); occupancy.rebuild(grid,w.x,w.y);
                const start=w.serialize();
                assert.equal(occupancy.admit(3,...outside,...inside,w.time),false);
                const one=w.serialize();
                assert.equal(occupancy.admit(1,...outside,...inside,w.time),false);
                const two=w.serialize();
                assert.deepEqual(one.admissionWaiting,[['market',[[3,w.time]]]]);
                assert.deepEqual(two.admissionWaiting,[['market',[[3,w.time],[1,w.time]]]]);
                await writeFile(firstState,JSON.stringify(one),{flag:'wx'});
                await writeFile(secondState,JSON.stringify(two),{flag:'wx'});
                for(const [path,last,wanted] of [[journalBase,one,one],[compacted,two,two]]) {
                    const lock=await lockSave(path);
                    try {
                        lock.assertHeld();
                        const store=await openPersistence(path,{compactAfter:2});
                        await store.save(start);
                        assert.equal((await store.save(one)).mode,'delta');
                        if(last===two) assert.equal((await store.save(two)).mode,'compacted');
                        const reopened=(await openPersistence(path)).state;
                        assert.deepEqual(World.deserialize(reopened).serialize(),wanted);
                    } finally { await lock.close(); }
                }
            """, journal_base, compacted, first_state, second_state, cwd=ref)
            self.assertEqual((made.returncode, made.stderr, made.stdout), (0, b"", b""))
            journal = journal_base.with_suffix(".json.journal")
            self.assertGreater(journal.stat().st_size, 0)
            compacted_journal = compacted.with_suffix(".json.journal")
            self.assertEqual(compacted_journal.read_bytes() if compacted_journal.exists() else b"", b"")
            self.assertFalse(compacted.with_suffix(".json.compact").exists())
            inputs = {path: snapshot(path) for path in folder.iterdir() if path.is_file()}

            def command(*args):
                child = invoke(native, *args)
                self.assertEqual((child.returncode, child.stderr), (0, b""), args)
                return child.stdout

            options = ("--native-bin", native, "--native-sha256", native_pin)
            def restore_pair(source, sibling, expected, requested_records, destination):
                audit = invoke(sys.executable, SCRIPTS / "audit-legacy-capture.py", source,
                               "--legacy-journal", sibling, "--expect-materialized", expected, "--emit-audit-pins")
                self.assertEqual((audit.returncode, audit.stderr), (0, b""), audit.stdout)
                audited = json.loads(audit.stdout)
                self.assertTrue(audited["expected_bytes_matched"])
                self.assertEqual(audited["records"], requested_records)
                pins = folder / (destination.name + ".pins")
                pins.write_text(json.dumps(audited["pins"], sort_keys=True))
                args = (sys.executable, SCRIPT, source, "--known-layout", "v0.4.126-base",
                        "--legacy-journal", sibling, "--capture-pins", pins, *options)
                plan = invoke(*args, "--preflight")
                self.assertEqual((plan.returncode, plan.stderr), (0, b""))
                staged = invoke(*args, "--publish", destination,
                                "--expect-plan-sha256", hashlib.sha256(plan.stdout).hexdigest())
                self.assertEqual((staged.returncode, staged.stderr), (0, b""))

            journal_checkpoint = folder / "native-journal.bin"
            first_control, second_control, compacted_checkpoint = (
                folder / "native-first.bin", folder / "native-second.bin", folder / "native-compact.bin"
            )
            rejected = project(compacted, "--publish", compacted_checkpoint, *options)
            self.assertEqual((rejected.returncode, rejected.stdout), (2, b""))
            self.assertFalse(compacted_checkpoint.exists())
            restore_pair(journal_base, journal, first_state, 1, journal_checkpoint)
            restore_pair(compacted, compacted_journal, second_state, 0, compacted_checkpoint)
            for source, output in ((first_state, first_control), (second_state, second_control)):
                opened = project(source, "--publish", output, *options)
                self.assertEqual((opened.returncode, opened.stderr), (0, b""), source.name)

            for candidate, control, slots in (
                (journal_checkpoint, first_control, [3]),
                (compacted_checkpoint, second_control, [3, 1]),
            ):
                self.assertEqual(candidate.read_bytes(), control.read_bytes())
                original_bytes = snapshot(candidate)
                status = command("status", candidate)
                self.assertEqual(status, command("status", control))
                self.assertEqual(
                    [line for line in status.splitlines() if line.startswith(b"wait\t")],
                    [f"wait\tmarket\t{slot}\t28800\t28800".encode("ascii") for slot in slots],
                )
                self.assertEqual(snapshot(candidate), original_bytes)
                for path in (candidate, control):
                    reply = command("advance", path, "archive-176-advance-0001", "100")
                    self.assertTrue(reply.startswith(b"receipt\tapplied\t1\t1\n"))
                self.assertEqual(candidate.read_bytes(), control.read_bytes())
            self.assertEqual({path: snapshot(path) for path in inputs}, inputs)
