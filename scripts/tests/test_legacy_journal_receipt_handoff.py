"""Receipt order and immutability during bounded replay of archived journal data."""

import hashlib
import io
import json
import os
from pathlib import Path
import struct
import subprocess
import tempfile
import unittest
import zipfile


DECODER = Path(__file__).resolve().parents[1] / "replay-legacy-v3-journal.mjs"
PINNED_HASH = "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab"
MAX_ARCHIVE = 2 * 1024 * 1024
ARRAYS = (
    "activity agentIds employer energy energyAcc goalX goalY health homeX homeY "
    "hunger hungerAcc jobs lastUpdate nextDecision routeCount routeCursor routeNodes "
    "social socialAcc state wallet workSeconds x y"
).split()
LIMIT = 1024


def json_bytes(value):
    return json.dumps(value, separators=(",", ":"), ensure_ascii=False).encode("utf-8")


def sha(data):
    return hashlib.sha256(data).hexdigest()


def base_world():
    return {
        "v": 3,
        "capacity": 1,
        "arrays": {name: [0] * (12 if name == "routeNodes" else 1) for name in ARRAYS},
    }


def receipt(index):
    return [f"neutral-receipt-{index:08}", sha(json_bytes(index)), {"ok": True, "result": index}]


def frame(base, journal):
    return struct.pack("<I", len(base)) + base + journal


def single_delta(before, after):
    base = base_world()
    if before is not None:
        base["commandReceipts"] = before
    raw = json_bytes(base)
    delta = {"fields": {"commandReceipts": after}, "arrays": {}}
    previous = sha(raw)
    record = {"seq": 1, "prev": previous, "delta": delta, "hash": sha(json_bytes([1, previous, delta]))}
    return frame(raw, json_bytes(record) + b"\n")


def decode(data):
    return subprocess.run(
        ["node", DECODER], input=data, capture_output=True, timeout=15, check=False,
        env={key: value for key, value in os.environ.items() if not key.upper().startswith("NODE_")},
    )


class ReceiptHandoff(unittest.TestCase):
    def assert_decoded(self, before, after):
        result = decode(single_delta(before, after))
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(json.loads(result.stdout)["commandReceipts"], after)

    def test_append_missing_legacy_field_and_correct_rollover(self):
        old = [receipt(i) for i in range(LIMIT)]
        self.assert_decoded(None, old[:2])
        self.assert_decoded(old[:2], old[:3])
        self.assert_decoded(old[:2], old[:2])
        self.assert_decoded(old, old[1:] + [receipt(LIMIT)])
        self.assert_decoded(old, [receipt(i) for i in range(LIMIT, 2 * LIMIT)])

    def test_checksummed_invalid_changes_do_not_emit_a_projection(self):
        old = [receipt(i) for i in range(LIMIT)]
        key, digest, response = old[0]
        changed_digest = [key, "f" * 64, response]
        changed_result = [key, digest, {"ok": True, "result": -1}]
        for before, after, reason in [
            (old[:2], [changed_digest, *old[1:3]], b"retained receipt"),
            (old[:2], [changed_result, *old[1:3]], b"retained receipt"),
            (old[:2], [old[1], old[0], old[2]], b"retained receipt"),
            (old[:2], [old[1], old[2]], b"retained receipt"),
            (old[:2], [old[1]], b"shortened receipt"),
            (old, old[1:] + [old[0]], b"outside the retained receipt overlap"),
            (old, [receipt(i) for i in range(LIMIT, 2 * LIMIT - 1)], b"shortened receipt"),
        ]:
            with self.subTest(reason=reason, first=after[0][0]):
                result = decode(single_delta(before, after))
                self.assertEqual(result.returncode, 2, result.stderr)
                self.assertEqual(result.stdout, b"")
                self.assertIn(reason, result.stderr)

    @unittest.skipUnless(os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "private pinned archive required")
    def test_actual_archived_receipt_store_and_writer_replay_together(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            with Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]).open("rb") as source:
                data = source.read(MAX_ARCHIVE + 1)
            self.assertLessEqual(len(data), MAX_ARCHIVE)
            self.assertEqual(sha(data), PINNED_HASH)
            with zipfile.ZipFile(io.BytesIO(data)) as archive:
                for name in ("command-receipts.mjs", "persistence.mjs"):
                    (root / name).write_bytes(archive.read("SimuMonde-v0.4.126/outils/" + name))
            (root / "seed.json").write_bytes(json_bytes(base_world()))
            subprocess.run(
                ["node", "--input-type=module", "-e", """
                    import assert from 'node:assert/strict';
                    import {readFile, writeFile} from 'node:fs/promises';
                    import {createReceipts, RECEIPT_LIMIT} from './command-receipts.mjs';
                    import {openPersistence} from './persistence.mjs';
                    const store = createReceipts();
                    const persistence = await openPersistence('archive.json');
                    const base = JSON.parse(await readFile('seed.json', 'utf8'));
                    const save = async mode => {
                        const current = {...base, commandReceipts:store.snapshot()};
                        assert.equal((await persistence.save(current)).mode, mode);
                        await writeFile('expected.json', JSON.stringify(current));
                    };
                    const add = i => {
                        const key = 'neutral-receipt-' + String(i).padStart(8, '0');
                        const command = {ordinal:i};
                        const prior = store.lookup(key, command);
                        assert.equal(prior.response, undefined);
                        store.record(key, prior.hash, {ok:true, result:i});
                    };
                    for (let i=0; i<RECEIPT_LIMIT-1; i++) add(i);
                    await save('checkpoint');
                    add(RECEIPT_LIMIT-1);
                    await save('delta');
                    add(RECEIPT_LIMIT);
                    await save('delta');
                    for (let i=RECEIPT_LIMIT+1; i<=2*RECEIPT_LIMIT; i++) add(i);
                    await save('delta');
                """],
                cwd=root, capture_output=True, timeout=15, check=True,
                env={key: value for key, value in os.environ.items() if not key.upper().startswith("NODE_")},
            )
            base = (root / "archive.json").read_bytes()
            journal = (root / "archive.json.journal").read_bytes()
            self.assertEqual(len(journal.splitlines()), 3)
            result = decode(frame(base, journal))
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stdout, (root / "expected.json").read_bytes())


if __name__ == "__main__":
    unittest.main()
