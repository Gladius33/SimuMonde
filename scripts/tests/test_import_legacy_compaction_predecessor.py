"""Actual v0.4.126 compaction interruption and read-only native materialization."""

import hashlib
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


def call(*args):
    return subprocess.run(list(map(str, args)), capture_output=True, timeout=30, check=False)


@unittest.skipUnless(
    all(os.environ.get(key) for key in ("SIMUMONDE_REFERENCE_ZIP",
                                       "SIMUMONDE_LEGACY_IMPORT_BIN",
                                       "SIMUMONDE_REGIONAL_TOWN_BIN")),
    "actual pinned archive and native CLI binaries required",
)
class ArchivedCompactionPredecessor(unittest.TestCase):
    def setUp(self):
        self.temp = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.engine = Path(os.environ["SIMUMONDE_LEGACY_IMPORT_BIN"]).resolve()
        self.town = Path(os.environ["SIMUMONDE_REGIONAL_TOWN_BIN"]).resolve()
        spec = importlib.util.spec_from_file_location("archive_reference", SCRIPTS / "verify-reference-browser.py")
        support = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(support)
        self.reference = support.extract_reference(
            Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), self.temp
        )
        subprocess.run(
            ["node", "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {randomBytes} from 'node:crypto';
                import {copyFile, readFile, writeFile} from 'node:fs/promises';
                import {World} from './src/core.mjs';
                import {createSimulationBackend} from './outils/backend.mjs';
                import {openPersistence} from './outils/persistence.mjs';
                import {lockSave} from './outils/save-lock.mjs';

                async function withLock(base, run) {
                    const lease=await lockSave(base);
                    try {
                        lease.assertHeld();
                        await run();
                    } finally {
                        await lease.close();
                    }
                }
                const interrupted = phase => observed => {
                    if(observed===phase) throw Error('test compaction interruption');
                };
                const world = new World(6,7341);
                const before = world.serialize();
                await withLock('previous.json', async()=>{
                    const disk=await openPersistence('previous.json',{
                        onPhase:interrupted('intent-synced')
                    });
                    assert.equal((await disk.save(before)).mode,'checkpoint');
                    for(let n=1;n<64;n++){
                        world.setPlayer(1000+n,900);
                        assert.equal((await disk.save(world.serialize())).mode,'delta');
                    }
                    assert(world.deliver());
                    const expected=world.serialize();
                    await assert.rejects(disk.save(expected),/test compaction interruption/);
                    await writeFile('expected.json',JSON.stringify(expected));
                });
                for(const phase of ['checkpoint-synced','journal-cleared']) {
                    const base = phase + '.json';
                    await withLock(base, async()=>{
                        const disk=await openPersistence(base,{compactAfter:1,onPhase:interrupted(phase)});
                        assert.equal((await disk.save(before)).mode,'checkpoint');
                        await copyFile(base, phase + '.predecessor.json');
                        await assert.rejects(disk.save(world.serialize()),/test compaction interruption/);
                    });
                }

                const service=await createSimulationBackend({
                    count:6, seed:7341, startClock:false, savePath:'receipt-source.json'
                });
                try {
                    const origin=new URL(service.url);
                    assert.equal(origin.hostname,'127.0.0.1');
                    const closed=service.world();
                    closed.businessCash[3]=50;
                    closed.workSeconds[5]=800;
                    closed.activity[5]=1;
                    assert(closed.setBuildingCapacity('market',0));
                    assert.equal((await service.save()).mode,'checkpoint');
                    const response=await fetch(new URL('/api/v1/command',origin),{
                        method:'POST',redirect:'error',signal:AbortSignal.timeout(3000),
                        headers:{authorization:'Bearer '+service.token,'content-type':'application/json',
                                 'Idempotency-Key':randomBytes(18).toString('hex')},
                        body:JSON.stringify({type:'settleClosedPayroll',firm:3})
                    });
                    assert.equal(response.status,200);
                    assert.equal((await response.json()).result.paid,2);
                } finally {
                    await service.close();
                }
                const source=await openPersistence('receipt-source.json');
                const unpaid=JSON.parse(await readFile('receipt-source.json','utf8'));
                assert.equal(source.state.commandReceipts.length,1);
                for(const phase of ['intent-synced','checkpoint-synced']) {
                    const base = phase==='intent-synced' ? 'receipt-pending' : 'receipt-published';
                    await withLock(base+'.json', async()=>{
                        const pending=await openPersistence(base+'.json',{
                            compactAfter:1,onPhase:interrupted(phase)
                        });
                        assert.equal((await pending.save(unpaid)).mode,'checkpoint');
                        await copyFile(base+'.json',base+'.predecessor.json');
                        await assert.rejects(pending.save(source.state),/test compaction interruption/);
                    });
                }
            """],
            cwd=self.reference, capture_output=True, timeout=25, check=True,
            env={key: value for key, value in os.environ.items()
                 if not key.upper().startswith("NODE_")},
        )

    def bundle(self, name):
        base = self.reference / name
        return (base, base.with_name(base.name + ".journal"),
                base.with_name(base.name + ".compact"), base.with_name(base.name + ".lock"))

    def options(self, source, *mode):
        return (sys.executable, SCRIPT, source, "--engine", self.engine, *mode,
                "--known-layout", "v0.4.126-central", "--fresh-local-counters")

    @staticmethod
    def select(journal, marker, predecessor=None):
        options = ("--legacy-journal", journal, "--legacy-compaction-intent", marker)
        if predecessor is not None:
            options += ("--legacy-compaction-predecessor", predecessor)
        return options

    def json_ok(self, *args):
        reply = call(*args)
        self.assertEqual(reply.returncode, 0, reply.stderr)
        return json.loads(reply.stdout)

    def refused(self, triplet, reason, *, stage="journal_validation", predecessor=None):
        base, journal, marker = triplet[:3]
        selected = self.select(journal, marker, predecessor)
        diagnostic = call(*self.options(base, "--check-regional-town"), *selected)
        self.assertEqual(diagnostic.returncode, 2, diagnostic.stderr)
        report = json.loads(diagnostic.stdout)
        self.assertEqual(report["status"], "incompatible")
        self.assertEqual(report["stage"], stage)
        self.assertIn(reason, report["reason"])
        target = self.temp / "never-created"
        seed = call(*self.options(base, "--seed-regional-town", target), *selected)
        self.assertEqual(seed.returncode, 2)
        self.assertEqual(seed.stdout, b"")
        self.assertIn(reason.encode(), seed.stderr)
        self.assertFalse(target.exists())
        return report

    def test_real_default_sixty_four_record_predecessor_materializes_without_writes(self):
        bundle = self.bundle("previous.json")
        base, journal, marker, _ = bundle
        frozen = {path: (path.read_bytes(), path.stat().st_mtime_ns) for path in bundle}
        self.assertEqual(len(frozen[journal][0].splitlines()), 64)
        self.assertEqual(json.loads(frozen[base][0])["treasury"], 6000)
        denied = call(*self.options(base, "--check-regional-town"), "--legacy-journal", journal)
        self.assertEqual(denied.returncode, 2)
        self.assertIn("compaction intent pending", json.loads(denied.stdout)["reason"])
        report = self.json_ok(*self.options(base, "--check-regional-town"), *self.select(journal, marker))
        self.assertEqual(report["journal_records"], 64)
        self.assertEqual(report["compaction_proof"], "verified_predecessor_materialization")

        seed, direct = (self.temp / name for name in ("materialized", "direct"))
        self.json_ok(*self.options(base, "--seed-regional-town", seed), *self.select(journal, marker))
        self.json_ok(*self.options(self.reference / "expected.json", "--seed-regional-town", direct))
        self.assertEqual(seed.read_bytes(), direct.read_bytes())
        cli = (self.town, "--legacy-central", "6")
        self.assertEqual(self.json_ok(*cli, "status", seed)["treasury"], 6075)
        self.assertEqual(self.json_ok(*cli, "advance", seed, 2),
                         self.json_ok(*cli, "advance", direct, 2))
        self.assertEqual(seed.read_bytes(), direct.read_bytes())
        for path, state in frozen.items():
            self.assertEqual((path.read_bytes(), path.stat().st_mtime_ns), state)

    def test_compaction_mismatches_successor_and_no_lease_refuse(self):
        bundle = self.bundle("previous.json")
        base, journal, marker, lease = bundle
        original_marker = json.loads(marker.read_bytes())
        original_journal = journal.read_bytes()
        for change, reason in (({"previous": "0" * 64}, "recorded predecessor"),
                               ({"journal": "0" * 64}, "complete recorded chain"),
                               ({"next": "0" * 64}, "recorded successor"),
                               ({"next": original_marker["previous"]}, "ambiguous equal")):
            with self.subTest(reason=reason):
                marker.write_text(json.dumps(original_marker | change), encoding="utf-8")
                self.refused(bundle, reason)
        rows = original_journal.splitlines(keepends=True)
        last = json.loads(rows[-1])
        corrupted = b"".join(rows[:-1]) + json.dumps(last | {"hash": "0" * 64}).encode() + b"\n"
        journal.write_bytes(corrupted)
        corrected_marker = original_marker | {"journal": hashlib.sha256(corrupted).hexdigest()}
        marker.write_text(json.dumps(corrected_marker), encoding="utf-8")
        self.refused(bundle, "journal digest mismatch")
        journal.write_bytes(original_journal)
        marker.write_text(json.dumps(original_marker), encoding="utf-8")
        lease.unlink()
        self.refused(bundle, "requires the original save lock marker")
        for phase in ("checkpoint-synced", "journal-cleared"):
            self.refused(self.bundle(phase + ".json"), "predecessor chain cannot be verified")

    def test_real_published_successor_proves_exact_retained_predecessor_chain(self):
        bundle = self.bundle("checkpoint-synced.json")
        base, journal, marker, _ = bundle
        predecessor = self.reference / "checkpoint-synced.predecessor.json"
        files = bundle + (predecessor,)
        frozen = {path: (path.read_bytes(), path.stat().st_mtime_ns) for path in files}
        selected = self.select(journal, marker, predecessor)
        diagnostic = self.json_ok(*self.options(base, "--check-regional-town"), *selected)
        self.assertEqual(diagnostic["compaction_proof"], "verified_published_successor")
        self.assertEqual(diagnostic["journal_records"], 1)
        seed, direct = (self.temp / name for name in ("successor-native", "direct"))
        self.json_ok(*self.options(base, "--seed-regional-town", seed), *selected)
        self.json_ok(*self.options(self.reference / "expected.json", "--seed-regional-town", direct))
        self.assertEqual(seed.read_bytes(), direct.read_bytes())
        cli = (self.town, "--legacy-central", "6")
        self.assertEqual(self.json_ok(*cli, "status", seed)["treasury"], 6075)
        self.assertEqual(self.json_ok(*cli, "advance", seed, 2),
                         self.json_ok(*cli, "advance", direct, 2))
        self.assertEqual(seed.read_bytes(), direct.read_bytes())
        for path, state in frozen.items():
            self.assertEqual((path.read_bytes(), path.stat().st_mtime_ns), state)

    def test_successor_route_does_not_fallback_or_accept_other_evidence(self):
        bundle = self.bundle("checkpoint-synced.json")
        predecessor = self.reference / "checkpoint-synced.predecessor.json"
        impostor = self.temp / "different.json"
        impostor.write_bytes(predecessor.read_bytes() + b"\n")
        self.refused(bundle, "evidence does not match the recorded predecessor", predecessor=impostor)
        self.refused(self.bundle("previous.json"), "requires the recorded published successor",
                     predecessor=predecessor)
        self.refused(self.bundle("journal-cleared.json"), "does not match the complete recorded chain",
                     predecessor=self.reference / "journal-cleared.predecessor.json")

    def test_successor_still_refuses_retained_historical_receipts(self):
        result = self.refused(
            self.bundle("receipt-published.json"), "cannot preserve their idempotency",
            stage="receipt_handoff", predecessor=self.reference / "receipt-published.predecessor.json",
        )
        self.assertEqual(result["compaction_proof"], "verified_published_successor")
        self.assertEqual(result["retained_receipt_count"], 1)

    def test_receipt_handoff_still_refuses_after_proven_compaction(self):
        bundle = self.bundle("receipt-pending.json")
        frozen = {path: path.read_bytes() for path in bundle}
        report = self.refused(bundle, "cannot preserve their idempotency", stage="receipt_handoff")
        self.assertEqual(report["compaction_proof"], "verified_predecessor_materialization")
        self.assertEqual(report["retained_receipt_count"], 1)
        for path, raw in frozen.items():
            self.assertEqual(path.read_bytes(), raw)


if __name__ == "__main__":
    unittest.main()
