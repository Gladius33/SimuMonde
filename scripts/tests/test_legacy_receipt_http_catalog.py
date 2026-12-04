"""Exact archived settleClosedPayroll HTTP receipt across a fresh backend process."""

import os
from pathlib import Path
import runpy
import subprocess
import tempfile
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]
NODE = r"""
import assert from 'node:assert/strict';
import {randomBytes} from 'node:crypto';
import {readFile, writeFile} from 'node:fs/promises';
import {createSimulationBackend} from './outils/backend.mjs';

const stage = process.argv[1];
const baseFile = 'catalog-synthetic-world.json';
const observation = 'catalog-synthetic-receipt.json';
const saved = async () => Promise.all([baseFile, baseFile + '.journal'].map(path => readFile(path)));
const backend = await createSimulationBackend({
    count: 6, seed: 7341, port: 0, savePath: baseFile, startClock: false,
});
const origin = new URL(backend.url);
async function submit(key, firm) {
    const response = await fetch(new URL('/api/v1/command', origin), {
        method: 'POST', redirect: 'error', signal: AbortSignal.timeout(3000),
        headers: {
            authorization: 'Bearer ' + backend.token, 'content-type': 'application/json',
            'Idempotency-Key': key,
        },
        body: JSON.stringify({type: 'settleClosedPayroll', firm}),
    });
    assert.match(response.headers.get('content-type'), /^application\/json\b/);
    const raw = await response.text();
    return {status: response.status, raw, json: JSON.parse(raw)};
}

try {
    assert.equal(origin.hostname, '127.0.0.1');
    assert(Number(origin.port) > 0);
    const world = backend.world();
    if (stage === 'commit') {
        world.businessCash[3] = 50;
        assert.equal(world.jobs[5], 3);
        world.workSeconds[5] = 800;
        world.activity[5] = 1;
        assert(world.setBuildingCapacity('market', 0));
        assert.deepEqual(world.serialize().legacyWageArrears, [[23, 2]]);
        assert(world.setBuildingCapacity('farm', 0));
        assert.equal((await backend.save()).mode, 'checkpoint');
        const key = randomBytes(18).toString('hex');
        const wallet = world.wallet[5];
        const first = await submit(key, 3);
        assert.equal(first.status, 200);
        assert.deepEqual(Object.keys(first.json).sort(), ['ok', 'result', 'tick', 'time']);
        assert.equal(first.json.ok, true);
        assert.equal(first.json.result.paid, 2);
        assert.equal(world.wallet[5], wallet + 2);
        await writeFile(observation, JSON.stringify({
            key, reply: first.raw, paidWallet: world.wallet[5],
        }), {flag: 'wx', mode: 0o600});
    } else {
        assert.equal(stage, 'retry');
        const proof = JSON.parse(await readFile(observation, 'utf8'));
        const before = await saved();
        const unchanged = JSON.stringify(world.serialize());
        assert.equal(world.wallet[5], proof.paidWallet);
        // Verify that the changed firm is a legitimate command argument in
        // this exact restored context, on a detached world only.
        const detached = world.constructor.deserialize(world.serialize());
        assert.equal(typeof detached.settleClosedPayroll(1).paid, 'number');

        const retry = await submit(proof.key, 3);
        assert.equal(retry.status, 200);
        assert.equal(retry.raw, proof.reply);
        assert.equal(JSON.stringify(backend.world().serialize()), unchanged);
        assert.deepEqual(await saved(), before);

        const conflict = await submit(proof.key, 1);
        assert.equal(conflict.status, 409);
        assert.deepEqual(Object.keys(conflict.json).sort(), ['error', 'ok']);
        assert.equal(conflict.json.ok, false);
        assert.equal(typeof conflict.json.error, 'string');
        assert(conflict.json.error.length > 0);
        assert.equal(JSON.stringify(backend.world().serialize()), unchanged);
        assert.deepEqual(await saved(), before);
    }
} finally {
    await backend.close();
}
"""


@unittest.skipUnless(os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private reference ZIP required")
class ArchivedReceiptHttpCatalog(unittest.TestCase):
    def test_retry_after_process_restart_and_conflict_leave_state_unchanged(self):
        extract = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))["extract_reference"]
        with tempfile.TemporaryDirectory(prefix="simumonde-historical-receipt-") as work:
            checkout = extract(Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), Path(work))
            env = {key: value for key, value in os.environ.items()
                   if not key.upper().startswith("NODE_")}
            checkpoint = tuple(checkout / name for name in (
                "catalog-synthetic-world.json", "catalog-synthetic-world.json.journal",
            ))
            committed = None
            for stage in ("commit", "retry"):
                result = subprocess.run(
                    ["node", "--input-type=module", "-e", NODE, stage],
                    cwd=checkout, env=env, stdin=subprocess.DEVNULL,
                    capture_output=True, timeout=20, check=False,
                )
                # Archived errors/assertions may include synthetic receipt
                # details; emit only a phase label, never subprocess streams.
                self.assertEqual(result.returncode, 0, f"archived receipt {stage} fixture failed")
                self.assertFalse(result.stdout or result.stderr, f"unexpected {stage} fixture output")
                captured = tuple(file.read_bytes() for file in checkpoint)
                if committed is None:
                    committed = captured
                else:
                    self.assertTrue(captured == committed, "retry process changed frozen files")
