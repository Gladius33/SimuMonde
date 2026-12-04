"""Frozen historical journal handoff comparison through the actual native queue."""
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


def invoke(*args, cwd=None, input_bytes=None, env=None):
    return subprocess.run(args, cwd=cwd, env=env, input=input_bytes, capture_output=True,
                          check=False, timeout=30)


@unittest.skipUnless(sys.platform.startswith("linux") and NODE and os.environ.get(
    "SIMUMONDE_LEGACY_GAME_QUEUE_BIN"), "Node and the built standalone native queue are required")
class NativeFrozenQueueHandoff(unittest.TestCase):
    def assert_pair_and_bare(self, folder, base, expected):
        binary = Path(os.environ["SIMUMONDE_LEGACY_GAME_QUEUE_BIN"]).resolve()
        native_pin = hashlib.sha256(binary.read_bytes()).hexdigest()
        journal = base.with_name(base.name + ".journal")
        pins = folder / "trusted-game-pins.json"
        options = [sys.executable, AUDIT, base, "--audit-legacy-journal",
                   "--legacy-journal", journal, "--expect-materialized", expected]
        evidence = invoke(*options, "--emit-audit-pins")
        self.assertEqual(evidence.returncode, 0, evidence.stderr or evidence.stdout)
        observed = json.loads(evidence.stdout)
        self.assertEqual((observed["status"], observed["records"], observed["expected_bytes_matched"]),
                         ("verified", 1, True))
        pins.write_bytes(dump(observed["pins"]))
        originals = {p: (p.read_bytes(), p.stat().st_mtime_ns) for p in (base, journal, pins, expected)}

        frozen = folder / "verified-journal.bin"
        bare = folder / "verified-published.bin"
        common = ("--native-bin", binary, "--native-sha256", native_pin)
        paired = invoke(sys.executable, MIGRATE, base, frozen, *common,
                        "--legacy-journal", journal, "--capture-pins", pins)
        self.assertEqual(paired.returncode, 0, paired.stderr)
        reference = invoke(sys.executable, MIGRATE, expected, bare, *common,
                           "--source-sha256", hashlib.sha256(expected.read_bytes()).hexdigest())
        self.assertEqual(reference.returncode, 0, reference.stderr)
        self.assertEqual(paired.stdout, reference.stdout)
        self.assertEqual(frozen.read_bytes(), bare.read_bytes())
        self.assertEqual(invoke(binary, "status", frozen).stdout, reference.stdout)
        self.assertEqual({p: (p.read_bytes(), p.stat().st_mtime_ns) for p in originals}, originals)

        # A legal re-encoding may materialize identical World bytes yet is
        # not the audited journal from which a native seed may be accepted.
        rejected = folder / "refused-journal.bin"
        journal.write_bytes(b" " + originals[journal][0])
        replay = invoke(*options)
        self.assertEqual(replay.returncode, 0, replay.stderr or replay.stdout)
        self.assertTrue(json.loads(replay.stdout)["expected_bytes_matched"])
        refused = invoke(sys.executable, MIGRATE, base, rejected, *common,
                         "--legacy-journal", journal, "--capture-pins", pins)
        self.assertEqual((refused.returncode, refused.stdout), (2, b""))
        self.assertNotIn(observed["pins"]["sha256"]["journal"].encode(), refused.stderr)
        self.assertNotIn(pins.name.encode(), refused.stderr)
        self.assertFalse(rejected.exists())
        self.assertEqual(journal.read_bytes(), b" " + originals[journal][0])
        for path in (base, pins, expected):
            self.assertEqual((path.read_bytes(), path.stat().st_mtime_ns), originals[path])
        return binary, frozen, bare, paired.stdout.decode("ascii").splitlines()

    def test_public_frozen_pair_and_bare_source_reopen_to_identical_native_queue(self):
        support = runpy.run_path(str(HERE / "test_export_legacy_game_queue.py"))
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            base, expected = folder / "captured-v3.json", folder / "materialized-v3.json"
            initial = support["fixture"]([[4, 20]])
            patch = {"time": 25.75, "tickCount": 18, "serviceWaiting": [[0, 25.25], [4, 20]]}
            delta = {"fields": patch, "arrays": {}}
            previous = hashlib.sha256(dump(initial)).hexdigest()
            row = {"seq": 1, "prev": previous, "delta": delta,
                   "hash": hashlib.sha256(dump([1, previous, delta])).hexdigest()}
            base.write_bytes(dump(initial))
            expected.write_bytes(dump(initial | patch))
            base.with_name(base.name + ".journal").write_bytes(dump(row) + b"\n")
            _, _, _, lines = self.assert_pair_and_bare(folder, base, expected)
            self.assertEqual(lines, [
                "scope\tlegacy-gameplay-service-queue", "frontier\t25.75\t18\t3",
                "waiting\t0\t25.25", "waiting\t2\t20",
            ])

    @unittest.skipUnless(os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private archive required")
    def test_archived_synced_journal_game_queue_migrates_and_continues_like_bare_copy(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            support = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))
            ref = support["extract_reference"](Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), folder)
            env = {k: v for k, v in os.environ.items() if not k.upper().startswith("NODE_")}
            prepared = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World,PLACES} from './src/core.mjs';
                import {openPersistence} from './outils/persistence.mjs';
                const world = new World(3,91);
                const place = PLACES[1];
                for (const i of [0,2]) {
                    world.health[i]=40;
                    world.x[i]=world.goalX[i]=place.x+20;
                    world.y[i]=world.goalY[i]=place.y+20;
                }
                world.time=28800; world.tickCount=7; world.medicine=0; world.activity[2]=5;
                world._serveDestinations(world.time,world.time);
                const owner=await openPersistence('base.json');
                await owner.save(world.serialize());
                world.activity[0]=5; world.time=28801.25;
                world._serveDestinations(world.time,world.time);
                assert.deepEqual([...world.serviceWaiting].sort((a,b)=>a[0]-b[0]),
                                 [[0,28801.25],[4,28800]]);
                const expected=world.serialize();
                await writeFile('expected.json',JSON.stringify(expected));
                const resumed=World.deserialize(expected);
                resumed.medicine=1; resumed.time=28801.75;
                resumed._serveDestinations(resumed.time,28801.25);
                assert.equal(resumed.health[0],40); assert.equal(resumed.health[2],60);
                assert.equal(resumed.medicine,0);
                assert.deepEqual([...resumed.serviceWaiting],[[0,28801.25]]);
            """, cwd=ref, env=env)
            self.assertEqual(prepared.returncode, 0, prepared.stderr)
            crash = invoke(NODE, "--input-type=module", "-e", """
                import {readFile} from 'node:fs/promises';
                import {openPersistence} from './outils/persistence.mjs';
                const owner=await openPersistence('base.json',{compactAfter:1,
                  onPhase: phase => {if (phase==='journal-synced') process.kill(process.pid,'SIGKILL');}});
                await owner.save(JSON.parse(await readFile('expected.json','utf8')));
            """, cwd=ref, env=env)
            self.assertEqual(crash.returncode, -signal.SIGKILL, crash.stderr)
            self.assertFalse((ref / "base.json.compact").exists())
            binary, frozen, bare, projected = self.assert_pair_and_bare(
                folder, ref / "base.json", ref / "expected.json",
            )
            self.assertEqual(projected, [
                "scope\tlegacy-gameplay-service-queue", "frontier\t28801.25\t7\t3",
                "waiting\t0\t28801.25", "waiting\t2\t28800",
            ])
            replies = [invoke(binary, "advance", p, "28801.75", "7", "1",
                              input_bytes=b"0\t40\n2\t40\n") for p in (frozen, bare)]
            for reply in replies:
                self.assertEqual(reply.returncode, 0, reply.stderr)
                self.assertEqual(reply.stdout.decode("ascii").splitlines()[2:],
                                 ["result\t0\t1\t1.75\t0\t0", "served\t2", "waiting\t0\t28801.25"])
            self.assertEqual(frozen.read_bytes(), bare.read_bytes())
