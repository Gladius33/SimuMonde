"""Refuse receipt-bearing native seeds rather than discard archived idempotency."""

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


def assert_output_contains_no_receipt(case, result, raw_receipt):
    for private in raw_receipt[:2]:
        value = private.encode()
        case.assertNotIn(value, result.stdout)
        case.assertNotIn(value, result.stderr)


class LegacyReceiptGuard(unittest.TestCase):
    def test_bad_receipt_shape_is_rejected_before_native_engine(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            base = root / "bad.json"
            target = root / "never-created"
            base.write_text(json.dumps({"v": 3, "commandReceipts": 42}), encoding="utf-8")
            options = (sys.executable, SCRIPT, base, "--engine", root / "not-invoked",
                       "--known-layout", "v0.4.126-central", "--fresh-local-counters")
            check = call(*options, "--check-regional-town")
            self.assertEqual(check.returncode, 2)
            result = json.loads(check.stdout)
            self.assertEqual(result["status"], "incompatible")
            self.assertEqual(result["stage"], "receipt_handoff")
            self.assertIn("malformed", result["reason"])
            self.assertNotIn("retained_receipt_count", result)
            seed = call(*options, "--seed-regional-town", target)
            self.assertEqual(seed.returncode, 2)
            self.assertIn(b"malformed", seed.stderr)
            self.assertFalse(target.exists())


@unittest.skipUnless(
    all(os.environ.get(key) for key in ("SIMUMONDE_REFERENCE_ZIP", "SIMUMONDE_LEGACY_IMPORT_BIN")),
    "actual pinned archive and native importer required",
)
class ArchivedReceiptHandoff(unittest.TestCase):
    def setUp(self):
        self.temp = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.engine = Path(os.environ["SIMUMONDE_LEGACY_IMPORT_BIN"]).resolve()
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
                import {createSimulationBackend} from './outils/backend.mjs';
                import {openPersistence} from './outils/persistence.mjs';
                const backend = await createSimulationBackend({
                    count: 6, seed: 7341, startClock: false, savePath: 'before.json'
                });
                try {
                    const base = new URL(backend.url);
                    assert.equal(base.hostname, '127.0.0.1');
                    const world = backend.world();
                    world.businessCash[3] = 50;
                    assert.equal(world.jobs[5], 3);
                    world.workSeconds[5] = 800;
                    world.activity[5] = 1;
                    assert(world.setBuildingCapacity('market', 0));
                    assert.deepEqual(world.serialize().legacyWageArrears,[[23,2]]);
                    assert.equal((await backend.save()).mode,'checkpoint');
                    const key = randomBytes(18).toString('hex');
                    const options = {
                        method:'POST', redirect:'error', signal:AbortSignal.timeout(3000),
                        headers:{authorization:'Bearer '+backend.token,
                                 'content-type':'application/json','Idempotency-Key':key},
                        body:JSON.stringify({type:'settleClosedPayroll',firm:3})
                    };
                    const wallet = world.wallet[5];
                    const first = await fetch(new URL('/api/v1/command',base),options);
                    assert.equal(first.status,200);
                    const paid=await first.json();
                    assert.equal(paid.result.paid,2);
                    const second=await fetch(new URL('/api/v1/command',base),options);
                    assert.equal(second.status,200);
                    assert.deepEqual(await second.json(),paid);
                    assert.equal(world.wallet[5],wallet+2);
                } finally {
                    await backend.close();
                }
                const imported=await openPersistence('before.json');
                assert.equal(imported.state.commandReceipts.length,1);
                const checkpoint=await openPersistence('retained.json');
                assert.equal((await checkpoint.save(imported.state)).mode,'checkpoint');
            """],
            cwd=self.reference, capture_output=True, timeout=20, check=True,
            env={key: value for key, value in os.environ.items()
                 if not key.upper().startswith("NODE_")},
        )
        self.base = self.reference / "before.json"
        self.journal = self.reference / "before.json.journal"
        self.retained = self.reference / "retained.json"
        self.receipt = json.loads(self.retained.read_bytes())["commandReceipts"][0]

    def options(self, source, *mode):
        return (sys.executable, SCRIPT, source, "--engine", self.engine, *mode,
                "--known-layout", "v0.4.126-central", "--fresh-local-counters")

    def denied(self, source, *extra):
        diagnostic = call(*self.options(source, "--check-regional-town"), *extra)
        self.assertEqual(diagnostic.returncode, 2, diagnostic.stderr)
        result = json.loads(diagnostic.stdout)
        self.assertEqual(result["status"], "incompatible")
        self.assertEqual(result["stage"], "receipt_handoff")
        self.assertEqual(result["retained_receipt_count"], 1)
        self.assertIn("cannot preserve their idempotency", result["reason"])
        assert_output_contains_no_receipt(self, diagnostic, self.receipt)
        target = self.temp / "never-created"
        refused = call(*self.options(source, "--seed-regional-town", target), *extra)
        self.assertEqual(refused.returncode, 2)
        self.assertEqual(refused.stdout, b"")
        self.assertIn(b"cannot preserve their idempotency", refused.stderr)
        assert_output_contains_no_receipt(self, refused, self.receipt)
        self.assertFalse(target.exists())

    def test_actual_retained_receipt_refused_from_base_and_authoritative_journal(self):
        saved = self.retained.read_bytes()
        original_base = self.base.read_bytes()
        raw = self.journal.read_bytes()
        self.assertEqual(len(raw.splitlines()), 1)
        self.assertEqual(json.loads(raw)["delta"]["fields"]["commandReceipts"], [self.receipt])
        self.assertEqual(json.loads(original_base)["commandReceipts"], [])
        self.denied(self.retained)
        self.denied(self.base, "--legacy-journal", self.journal)
        for option in ("--seed-east", "--seed-regional"):
            target = self.temp / "no-other-destination"
            extra = ("--fresh-local-counters",) if option == "--seed-regional" else ()
            result = call(sys.executable, SCRIPT, self.retained, "--engine", self.engine,
                          option, target, *extra)
            self.assertEqual(result.returncode, 2)
            self.assertIn(b"cannot preserve their idempotency", result.stderr)
            self.assertFalse(target.exists())
            assert_output_contains_no_receipt(self, result, self.receipt)
        classified = call(sys.executable, SCRIPT, self.retained, "--classify-legacy-source")
        self.assertEqual(classified.returncode, 2)
        self.assertEqual(json.loads(classified.stdout)["disposition"], "receipt_handoff_unsupported")
        assert_output_contains_no_receipt(self, classified, self.receipt)

        # A detached synthetic pre-command state with its original empty
        # receipt envelope is still valid. No receipt is removed or bypassed.
        earlier = self.temp / "pre-command.json"
        earlier.write_bytes(original_base)
        target = self.temp / "valid-seed"
        accepted = call(*self.options(earlier, "--seed-regional-town", target))
        self.assertEqual(accepted.returncode, 0, accepted.stderr)
        self.assertTrue(target.is_file())

        analysis = call(sys.executable, SCRIPT, self.retained, "--engine", self.engine)
        self.assertEqual(analysis.returncode, 0, analysis.stderr)
        assert_output_contains_no_receipt(self, analysis, self.receipt)
        self.assertEqual(self.base.read_bytes(), original_base)
        self.assertEqual(self.journal.read_bytes(), raw)
        self.assertEqual(self.retained.read_bytes(), saved)

    def test_verified_record_cannot_shorten_retained_receipt_owner(self):
        before = self.journal.read_bytes()
        first = json.loads(before)
        delta = {"fields": {"commandReceipts": []}, "arrays": {}}
        metadata = [2, first["hash"], delta]
        fake = {"seq": 2, "prev": first["hash"], "delta": delta,
                "hash": hashlib.sha256(json.dumps(metadata, separators=(",", ":")).encode()).hexdigest()}
        changed = before + json.dumps(fake, separators=(",", ":")).encode() + b"\n"
        staged = self.temp / "synthetic-base.json"
        journal = self.temp / "synthetic-base.json.journal"
        staged.write_bytes(self.base.read_bytes())
        journal.write_bytes(changed)
        result = call(*self.options(staged, "--check-regional-town"), "--legacy-journal", journal)
        self.assertEqual(result.returncode, 2, result.stderr)
        diagnostic = json.loads(result.stdout)
        self.assertEqual(diagnostic["stage"], "journal_validation")
        self.assertIn("shortened receipt envelope", diagnostic["reason"])
        assert_output_contains_no_receipt(self, result, self.receipt)
        self.assertEqual(journal.read_bytes(), changed)
        self.assertEqual(self.journal.read_bytes(), before)


if __name__ == "__main__":
    unittest.main()
