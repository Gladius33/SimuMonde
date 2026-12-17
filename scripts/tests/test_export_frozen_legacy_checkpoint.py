"""Reopen an actual committed checkpoint after the original writer dies."""
import hashlib
import json
import os
from pathlib import Path
import runpy
import selectors
import shutil
import signal
import subprocess
import sys
import tempfile
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]
ARCHIVE = os.environ.get("SIMUMONDE_REFERENCE_ZIP")
NODE = shutil.which("node")
ARCHIVED = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def call(*args, **kwargs):
    return subprocess.run(list(map(str, args)), capture_output=True, timeout=30, **kwargs)


class FrozenCheckpointReceipt(unittest.TestCase):
    def test_compare_existing_requires_exact_snapshot_and_leaves_file_untouched(self):
        fixture = runpy.run_path(str(SCRIPTS / "tests/test_migrate_pinned_legacy_navigation.py"))["fixture"]()
        with tempfile.TemporaryDirectory() as directory:
            existing = Path(directory) / "frozen.json"
            raw = json.dumps(fixture).encode("ascii")
            existing.write_bytes(raw)
            command = (sys.executable, "-B", SCRIPTS / "export-frozen-legacy-checkpoint.py",
                       "--verify-existing", existing, "--expect-snapshot-sha256")
            mtime = existing.stat().st_mtime_ns
            result = call(*command, sha(raw))
            self.assertEqual((result.returncode, result.stderr), (0, b""))
            self.assertTrue(json.loads(result.stdout)["existing_bytes_verified"])
            self.assertEqual((existing.read_bytes(), existing.stat().st_mtime_ns), (raw, mtime))
            # Different bytes under the approved pin, and a freshly pinned
            # non-checkpoint image, must both fail without mutating the input.
            changed = b'{"v":3}'
            existing.write_bytes(changed)
            for pin in (sha(raw), sha(changed)):
                refused = call(*command, pin)
                self.assertEqual((refused.returncode, refused.stdout), (2, b""))
            self.assertEqual(existing.read_bytes(), changed)


@unittest.skipUnless(ARCHIVE and NODE and sys.platform.startswith("linux"),
                     "requires the pinned historical backend on Linux")
class FrozenCheckpointExport(unittest.TestCase):
    def writer(self, reference, source, create):
        cmd = """
            import assert from 'node:assert/strict';
            import {createSimulationBackend} from './outils/backend.mjs';
            const [file,create]=process.argv.slice(1);
            const svc=await createSimulationBackend({savePath:file,startClock:false,count:10});
            if (create==='1') {
                await svc.save();
                svc.step(3);
                await svc.save();
            }
            assert.equal(svc.world().tickCount,3);
            console.log('READY:3');
        """
        process = subprocess.Popen([NODE, "--input-type=module", "-e", cmd, str(source), str(int(create))],
                                   cwd=reference, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                   stderr=subprocess.PIPE, env=self.env)
        try:
            with selectors.DefaultSelector() as ready:
                ready.register(process.stdout, selectors.EVENT_READ)
                self.assertTrue(ready.select(10), "archived backend did not become ready")
                self.assertEqual(process.stdout.readline(), b"READY:3\n")
        except BaseException:
            self.stop(process)
            raise
        self.addCleanup(self.stop, process)
        return process

    @staticmethod
    def stop(process):
        if process.poll() is None:
            process.kill()
        return process.communicate(timeout=10)

    def test_compaction_export_review_requires_exact_lineage_and_never_publishes(self):
        env = {k: v for k, v in os.environ.items() if not k.upper().startswith("NODE_")}
        work = Path(self.enterContext(tempfile.TemporaryDirectory()))
        ref = ARCHIVED["extract_reference"](Path(ARCHIVE).resolve(), work)
        source_helper = runpy.run_path(str(SCRIPTS / "legacy-source-reader.py"))
        fixture = call(NODE, "--input-type=module", "-e", '''
            import assert from 'node:assert/strict';
            import {copyFile,writeFile} from 'node:fs/promises';
            import {World} from './src/core.mjs';
            import {openPersistence} from './outils/persistence.mjs';
            import {lockSave} from './outils/save-lock.mjs';
            for(const phase of ['intent-synced','checkpoint-synced']){
                const name=phase+'.json', lease=await lockSave(name);
                try {
                    const disk=await openPersistence(name,{compactAfter:1,onPhase:observed=>{
                        if(observed===phase) throw Error('intentional interruption');
                    }});
                    const world=new World(4,93);
                    assert.equal((await disk.save(world.serialize())).mode,'checkpoint');
                    await copyFile(name,phase+'.predecessor.json');
                    world.setPlayer(714,905);
                    const wanted=world.serialize();
                    await assert.rejects(disk.save(wanted),/intentional interruption/);
                    await writeFile(phase+'.expected.json',JSON.stringify(wanted));
                } finally {await lease.close();}
            }
        ''', cwd=ref, env=env)
        self.assertEqual((fixture.returncode, fixture.stderr), (0, b""))
        for phase, mode in (("intent-synced", "verified_predecessor_materialization"),
                            ("checkpoint-synced", "verified_published_successor")):
            with self.subTest(phase=phase):
                base = ref / (phase + ".json")
                journal, intent = (Path(str(base) + suffix) for suffix in (".journal", ".compact"))
                predecessor = ref / (phase + ".predecessor.json") if phase == "checkpoint-synced" else None
                expected = (ref / (phase + ".expected.json")).read_bytes()
                evidence = {}
                observed, records = source_helper["historical_source"](
                    base, journal, intent, predecessor, evidence=evidence)
                self.assertEqual((observed, records, evidence["evidence"]), (expected, 1, mode))
                pins = work / (phase + ".pins.json")
                pins.write_text(json.dumps(evidence), encoding="utf-8")
                cmd = (sys.executable, "-B", SCRIPTS / "export-frozen-legacy-checkpoint.py",
                       base, "--journal", journal, "--capture-pins", pins)
                flags = ("--compaction-intent", intent)
                if predecessor is not None:
                    flags += ("--predecessor", predecessor)
                paths = [base, journal, intent, Path(str(base) + ".lock")]
                if predecessor is not None:
                    paths.append(predecessor)
                original = {p: (p.read_bytes(), p.stat().st_mtime_ns) for p in paths}

                checked = call(*cmd, *flags)
                self.assertEqual((checked.returncode, checked.stderr), (0, b""))
                plan = json.loads(checked.stdout)
                self.assertEqual(plan["source"], evidence)
                self.assertEqual(plan["snapshot_sha256"], sha(expected))
                self.assertFalse(plan["published"])
                self.assertFalse(plan["world_state_migrated"])

                destination = work / "not-exported.json"
                invalid = [(), (*flags, "--destination", destination,
                                "--expect-plan-sha256", sha(checked.stdout))]
                if predecessor is not None:
                    invalid.append(("--compaction-intent", intent))
                for extra in invalid:
                    refused = call(*cmd, *extra)
                    self.assertEqual((refused.returncode, refused.stdout), (2, b""))
                self.assertFalse(destination.exists())
                pins.write_text(json.dumps(evidence | {"sha256": evidence["sha256"] |
                                                        {"materialized": "0" * 64}}), encoding="utf-8")
                refused = call(*cmd, *flags)
                self.assertEqual((refused.returncode, refused.stdout), (2, b""))
                self.assertEqual({p: (p.read_bytes(), p.stat().st_mtime_ns) for p in paths}, original)

    def test_exact_frozen_export_after_sigkill_and_active_writer_refusal(self):
        self.env = {k: v for k, v in os.environ.items() if not k.upper().startswith("NODE_")}
        work = Path(self.enterContext(tempfile.TemporaryDirectory()))
        ref = ARCHIVED["extract_reference"](Path(ARCHIVE).resolve(), work)
        source = ref / "world.json"
        journal, lock = ref / "world.json.journal", ref / "world.json.lock"
        original = self.writer(ref, source, True)
        self.stop(original)
        self.assertEqual(original.returncode, -signal.SIGKILL)
        # Reopening via the historical backend proves the save's observed
        # counter. Read exact stable bytes with its persistence implementation
        # while it is not holding the writer lease.
        observer = self.writer(ref, source, False)
        self.stop(observer)
        self.assertEqual(observer.returncode, -signal.SIGKILL)
        oracle = call(NODE, "--input-type=module", "-e", """
            import {openPersistence} from './outils/persistence.mjs';
            const disk=await openPersistence(process.argv[1]);
            process.stdout.write(JSON.stringify(disk.state));
        """, source, cwd=ref, env=self.env)
        self.assertEqual((oracle.returncode, oracle.stderr), (0, b""))
        self.assertEqual(json.loads(oracle.stdout)["tickCount"], 3)
        expected = work / "trusted-archived-exact.json"
        expected.write_bytes(oracle.stdout)
        source_paths = (source, journal, lock)
        before = {p: p.read_bytes() for p in source_paths}
        audited = call(sys.executable, "-B", SCRIPTS / "audit-legacy-capture.py",
                       source, "--legacy-journal", journal,
                       "--expect-materialized", expected, "--emit-audit-pins")
        self.assertEqual((audited.returncode, audited.stderr), (0, b""))
        pins = work / "trusted-pins.json"
        pins.write_text(json.dumps(json.loads(audited.stdout)["pins"]), encoding="ascii")
        base = (sys.executable, "-B", SCRIPTS / "export-frozen-legacy-checkpoint.py",
                source, "--journal", journal, "--capture-pins", pins)
        inspected = call(*base)
        self.assertEqual((inspected.returncode, inspected.stderr), (0, b""))
        plan = json.loads(inspected.stdout)
        self.assertEqual(plan["snapshot_sha256"], sha(oracle.stdout))
        self.assertFalse(plan["published"] or plan["world_state_migrated"])

        output = work / "received.json"
        commit = (*base, "--destination", output, "--expect-plan-sha256", sha(inspected.stdout))
        live = self.writer(ref, source, False)
        try:
            denied = call(*commit)
            self.assertEqual((denied.returncode, denied.stdout, output.exists()), (2, b"", False))
        finally:
            self.stop(live)
        wrong = call(*commit[:-1], "0" * 64)
        self.assertEqual((wrong.returncode, wrong.stdout, output.exists()), (2, b"", False))
        result = call(*commit)
        self.assertEqual((result.returncode, result.stderr), (0, b""))
        self.assertTrue(json.loads(result.stdout)["published"])
        self.assertEqual(output.read_bytes(), oracle.stdout)
        self.assertEqual(call(*commit).returncode, 2)
        self.assertEqual(output.read_bytes(), oracle.stdout)
        self.assertEqual({p: p.read_bytes() for p in source_paths}, before)
        original_output = output.read_bytes(), output.stat().st_mtime_ns
        detached = (sys.executable, "-B", SCRIPTS / "export-frozen-legacy-checkpoint.py",
                    "--verify-existing", output, "--expect-snapshot-sha256")
        accepted = call(*detached, plan["snapshot_sha256"])
        self.assertEqual((accepted.returncode, accepted.stderr), (0, b""))
        receipt = json.loads(accepted.stdout)
        self.assertTrue(receipt["existing_bytes_verified"])
        self.assertFalse(receipt["journal_replayed"] or receipt["published"])
        for refusal in (call(*detached, "0" * 64), call(*detached[:-2], work / "missing.json",
                                                      "--expect-snapshot-sha256", plan["snapshot_sha256"])):
            self.assertEqual((refusal.returncode, refusal.stdout), (2, b""))
        self.assertEqual((output.read_bytes(), output.stat().st_mtime_ns), original_output)

        # The exact copy still only qualifies for individual explicitly pinned
        # native projections, not an authoritative full-World restart.
        nav = call(sys.executable, "-B", SCRIPTS / "migrate-pinned-legacy-navigation.py", output,
                   "--source-sha256", sha(oracle.stdout), "--known-layout", "v0.4.126-base")
        self.assertEqual(nav.returncode, 0, nav.stderr)
        self.assertTrue(nav.stdout)

        binary_path = os.environ.get("SIMUMONDE_HISTORICAL_NAVIGATION_BIN")
        if binary_path:
            binary = Path(binary_path).resolve()
            opts = (sys.executable, "-B", SCRIPTS / "migrate-pinned-legacy-navigation.py",
                    output, "--source-sha256", sha(oracle.stdout), "--known-layout", "v0.4.126-base",
                    "--native-bin", binary, "--native-sha256", sha(binary.read_bytes()))
            readback = call(*opts, "--preflight-exact-source")
            self.assertEqual((readback.returncode, readback.stderr), (0, b""))
            native = work / "native-navigation.ckpt"
            seed = call(*opts, "--publish", native,
                        "--expect-source-plan-sha256", sha(readback.stdout))
            self.assertEqual((seed.returncode, seed.stderr), (0, b""))
            reopened = call(binary, "status", native)
            self.assertEqual((reopened.returncode, reopened.stderr), (0, b""))
            lines = reopened.stdout.splitlines()
            self.assertEqual(lines[0], b"scope\tlegacy-base-navigation-cut")
            fields = lines[1].split(b"\t")
            self.assertEqual((int(fields[2]), int(fields[5])), (10, 3))


if __name__ == "__main__":
    unittest.main()
