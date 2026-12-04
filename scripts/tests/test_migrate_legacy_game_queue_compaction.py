"""One-way native handoffs from explicitly proven compaction cuts."""
import hashlib
import json
import os
from pathlib import Path
import runpy
import shutil
import signal
import subprocess
import sys
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
SCRIPTS = HERE.parent
AUDIT = SCRIPTS / "import-legacy-economy.py"
MIGRATE = SCRIPTS / "migrate-pinned-legacy-game-queue.py"
NODE = shutil.which("node")


def dump(value):
    return json.dumps(value, separators=(",", ":"), ensure_ascii=True).encode("ascii")


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def invoke(*args, cwd=None, input_bytes=None, env=None):
    return subprocess.run(args, cwd=cwd, env=env, input=input_bytes, capture_output=True,
                          check=False, timeout=30)


@unittest.skipUnless(sys.platform.startswith("linux") and NODE and os.environ.get(
    "SIMUMONDE_LEGACY_GAME_QUEUE_BIN"), "Node and the built standalone Linux queue are required")
class NativeExplicitCompactionHandoff(unittest.TestCase):
    def assert_native_matches_known_materialized(self, folder, base, expected, predecessor, mode):
        journal = base.with_name(base.name + ".journal")
        marker = base.with_name(base.name + ".compact")
        lease = base.with_name(base.name + ".lock")
        opts = ["--legacy-journal", journal, "--legacy-compaction-intent", marker]
        if predecessor is not None:
            opts += ["--legacy-compaction-predecessor", predecessor]
        audit = invoke(sys.executable, AUDIT, base, "--audit-legacy-journal",
                       "--expect-materialized", expected, "--emit-audit-pins", *opts)
        self.assertEqual(audit.returncode, 0, audit.stderr or audit.stdout)
        observed = json.loads(audit.stdout)
        self.assertEqual((observed["status"], observed["evidence"], observed["records"],
                          observed["expected_bytes_matched"]), ("verified", mode, 1, True))
        pins = folder / "trusted-cut-pins.json"
        pins.write_bytes(dump(observed["pins"]))
        paths = [base, journal, marker, lease, expected, pins]
        if predecessor is not None:
            paths.append(predecessor)
        before = {p: (p.read_bytes(), p.stat().st_mtime_ns) for p in paths}

        binary = Path(os.environ["SIMUMONDE_LEGACY_GAME_QUEUE_BIN"]).resolve()
        native = ("--native-bin", binary, "--native-sha256", sha(binary.read_bytes()))
        compacted, bare = folder / "native-compact.bin", folder / "native-known.bin"
        left = invoke(sys.executable, MIGRATE, base, compacted, *native, "--capture-pins", pins, *opts)
        self.assertEqual(left.returncode, 0, left.stderr)
        right = invoke(sys.executable, MIGRATE, expected, bare, *native,
                       "--source-sha256", sha(before[expected][0]))
        self.assertEqual(right.returncode, 0, right.stderr)
        self.assertEqual(left.stdout, right.stdout)
        self.assertEqual(compacted.read_bytes(), bare.read_bytes())

        refused = folder / "no-publication.bin"
        options = [("--legacy-journal", journal)]
        if predecessor is not None:
            options.append(tuple(opts[:4]))
        for partial in options:
            missing = invoke(sys.executable, MIGRATE, base, refused, *native,
                             "--capture-pins", pins, *partial)
            self.assertEqual((missing.returncode, missing.stdout), (2, b""))
            self.assertFalse(refused.exists())

        # Intact replay evidence with different intent bytes may not travel
        # through a previously accepted pin. The native output stays absent.
        original = before[marker][0]
        marker.write_bytes(original + b"\n")
        edited = invoke(sys.executable, MIGRATE, base, refused, *native, "--capture-pins", pins, *opts)
        self.assertEqual((edited.returncode, edited.stdout), (2, b""))
        self.assertNotIn(marker.name.encode(), edited.stderr)
        self.assertFalse(refused.exists())
        self.assertEqual(marker.read_bytes(), original + b"\n")
        for path in paths:
            if path != marker:
                self.assertEqual((path.read_bytes(), path.stat().st_mtime_ns), before[path])
        return binary, compacted, bare, left.stdout.decode("ascii").splitlines()

    def test_public_explicit_compaction_predecessor_and_successor_match_native_copy(self):
        support = runpy.run_path(str(HERE / "test_export_legacy_game_queue.py"))
        fixture = support["fixture"]
        for successor in (False, True):
            with self.subTest(successor=successor), tempfile.TemporaryDirectory() as work:
                folder = Path(work)
                base, expected = folder / "published.json", folder / "verified-known.json"
                previous = fixture([[4, 20]])
                changes = {"time": 25.75, "tickCount": 18, "serviceWaiting": [[0, 25.25], [4, 20]]}
                raw_base, raw_target = dump(previous), dump(previous | changes)
                delta = {"fields": changes, "arrays": {}}
                base_hash = sha(raw_base)
                record = {"seq": 1, "prev": base_hash, "delta": delta,
                          "hash": sha(dump([1, base_hash, delta]))}
                journal = dump(record) + b"\n"
                expected.write_bytes(raw_target)
                base.write_bytes(raw_target if successor else raw_base)
                base.with_name(base.name + ".journal").write_bytes(journal)
                base.with_name(base.name + ".compact").write_bytes(dump({
                    "previous": base_hash, "next": sha(raw_target), "journal": sha(journal),
                }))
                base.with_name(base.name + ".lock").write_bytes(b"synthetic-released-lease")
                predecessor = folder / "old.json" if successor else None
                if predecessor is not None:
                    predecessor.write_bytes(raw_base)
                _, _, _, lines = self.assert_native_matches_known_materialized(
                    folder, base, expected, predecessor,
                    "verified_published_successor" if successor else "verified_predecessor_materialization",
                )
                self.assertEqual(lines[-2:], ["waiting\t0\t25.25", "waiting\t2\t20"])

    @unittest.skipUnless(os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private archive required")
    def test_archived_compaction_cuts_handoff_only_when_complete_evidence_survives(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            support = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))
            ref = support["extract_reference"](Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), folder)
            env = {k: v for k, v in os.environ.items() if not k.upper().startswith("NODE_")}
            resume = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World,PLACES} from './src/core.mjs';
                const world = new World(3,91);
                const place = PLACES[1];
                for (const i of [0,2]) {
                    world.health[i]=40;
                    world.x[i]=world.goalX[i]=place.x+20;
                    world.y[i]=world.goalY[i]=place.y+20;
                }
                world.time=28800; world.tickCount=7; world.medicine=0; world.activity[2]=5;
                world._serveDestinations(world.time,world.time);
                await writeFile('initial-game.json',JSON.stringify(world.serialize()));
                world.activity[0]=5; world.time=28801.25;
                world._serveDestinations(world.time,world.time);
                await writeFile('expected-game.json',JSON.stringify(world.serialize()));
                const recovered=World.deserialize(world.serialize());
                recovered.medicine=1; recovered.time=28801.75;
                recovered._serveDestinations(recovered.time,28801.25);
                assert.equal(recovered.medicine,0);
                assert.equal(recovered.health[2],60);
                assert.deepEqual([...recovered.serviceWaiting],[[0,28801.25]]);
            """, cwd=ref, env=env)
            self.assertEqual(resume.returncode, 0, resume.stderr)
            expected = ref / "expected-game.json"
            for phase in ("intent-synced", "checkpoint-synced", "journal-cleared"):
                with self.subTest(phase=phase):
                    cut = folder / phase
                    cut.mkdir()
                    base, predecessor = cut / "base.json", cut / "retained-old.json"
                    stopped = invoke(NODE, "--input-type=module", "-e", """
                        import {copyFile,readFile} from 'node:fs/promises';
                        import {openPersistence} from './outils/persistence.mjs';
                        import {lockSave} from './outils/save-lock.mjs';
                        const [base,predecessor,phase]=process.argv.slice(1);
                        const lock=await lockSave(base);
                        try {
                          lock.assertHeld();
                          const disk=await openPersistence(base,{compactAfter:1,onPhase: current=>{
                            if(current===phase)process.kill(process.pid,'SIGKILL');
                          }});
                          await disk.save(JSON.parse(await readFile('initial-game.json','utf8')));
                          await copyFile(base,predecessor);
                          await disk.save(JSON.parse(await readFile('expected-game.json','utf8')));
                        } finally { await lock.close(); }
                    """, base, predecessor, phase, cwd=ref, env=env)
                    self.assertEqual(stopped.returncode, -signal.SIGKILL, stopped.stderr)
                    if phase == "journal-cleared":
                        journal = base.with_name(base.name + ".journal")
                        intent = base.with_name(base.name + ".compact")
                        self.assertEqual(journal.read_bytes(), b"")
                        rejected = invoke(sys.executable, AUDIT, base, "--audit-legacy-journal",
                                          "--legacy-journal", journal, "--legacy-compaction-intent", intent,
                                          "--legacy-compaction-predecessor", predecessor, "--emit-audit-pins")
                        self.assertNotEqual(rejected.returncode, 0)
                        self.assertNotIn("pins", json.loads(rejected.stdout))
                        continue
                    binary, native, control, status = self.assert_native_matches_known_materialized(
                        cut, base, expected, None if phase == "intent-synced" else predecessor,
                        "verified_predecessor_materialization" if phase == "intent-synced"
                        else "verified_published_successor",
                    )
                    self.assertEqual(status[-2:], ["waiting\t0\t28801.25", "waiting\t2\t28800"])
                    for path in (native, control):
                        response = invoke(binary, "advance", path, "28801.75", "7", "1",
                                          input_bytes=b"0\t40\n2\t40\n")
                        self.assertEqual(response.returncode, 0, response.stderr)
                        self.assertEqual(response.stdout.decode("ascii").splitlines()[2:],
                                         ["result\t0\t1\t1.75\t0\t0", "served\t2",
                                          "waiting\t0\t28801.25"])
                    self.assertEqual(native.read_bytes(), control.read_bytes())
