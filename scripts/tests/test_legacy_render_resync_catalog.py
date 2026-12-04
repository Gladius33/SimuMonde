"""Private archive proof of the real HTTP render stream's eviction/resync path."""

import hashlib
import io
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import unittest
import zipfile


ARCHIVE_HASH = "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab"
MAX_ARCHIVE = 2 * 1024 * 1024
NODE = r"""
import assert from 'node:assert/strict';
import {createSimulationBackend} from './outils/backend.mjs';
import {applyRenderPacket} from './src/render-stream.mjs';

const backend = await createSimulationBackend({count:100, seed:7341, startClock:false});
try {
    const base = new URL(backend.url);
    assert.equal(base.hostname, '127.0.0.1');
    const world = backend.world();
    const read = async (route, revision) => {
        const url = new URL('/api/v1/' + route, base);
        url.searchParams.set('limit', '50');
        if (revision !== undefined) url.searchParams.set('base', String(revision));
        const before = JSON.stringify(world.serialize());
        const response = await fetch(url, {redirect:'error', signal:AbortSignal.timeout(3000)});
        assert.equal(response.status, 200);
        const packet = await response.json();
        assert.equal(JSON.stringify(world.serialize()), before);
        return packet;
    };
    const exactKeys = (object, expected) =>
        assert.deepEqual(Object.keys(object).sort(), expected.split(' ').sort());
    const fullShape = frame => {
        exactKeys(frame, 'api epoch tick time limit entities revision');
        assert.equal(frame.api, 1);
        assert.equal(frame.limit, 50);
        assert.ok(frame.entities.length > 10);
        for (const entity of frame.entities) {
            exactKeys(entity, 'id x y z activity state health job');
        }
    };
    const deltaShape = packet =>
        exactKeys(packet, 'api epoch baseTick tick time limit upsert remove order baseRevision revision');
    const withoutRevision = ({revision, ...frame}) => frame;
    const moveVisible = (frame, by) => {
        const visible = frame.entities[0];
        const slot = world.agentIds.indexOf(visible.id);
        assert.ok(slot >= 0);
        world.x[slot] += by;
        return visible.id;
    };

    const open = await read('render-stream');
    exactKeys(open, 'full');
    const first = open.full;
    fullShape(first);
    const changed = moveVisible(first, 0.125);
    const delta = await read('render-stream', first.revision);
    deltaShape(delta);
    assert.equal(delta.baseRevision, first.revision);
    assert.equal(delta.tick, first.tick);
    assert.equal(delta.baseTick, first.tick);
    assert.deepEqual(delta.upsert.map(e => e.id), [changed]);
    assert.deepEqual(delta.remove, []);
    const reconstructed = applyRenderPacket(first, delta);
    assert.deepEqual(withoutRevision(reconstructed), await read('render'));

    // The backend owns an eight-frame shared history. The first revision was
    // valid above; after six more publications it is still the oldest one.
    for (let i=0; i<6; i++) await read('render-stream');
    const lastUse = await read('render-stream', first.revision);
    deltaShape(lastUse);
    assert.equal(lastUse.baseRevision, first.revision);
    const resync = await read('render-stream', first.revision);
    exactKeys(resync, 'full');
    fullShape(resync.full);
    assert.equal(resync.full.revision, lastUse.revision + 1);
    assert.equal(resync.full.epoch, first.epoch);
    assert.equal(resync.full.tick, first.tick);
    const recovered = applyRenderPacket(first, resync);
    assert.deepEqual(withoutRevision(recovered), await read('render'));

    // A real subsequent sparse update must apply to the recovered revision,
    // but no longer to a locally retained copy of the old valid baseline.
    const changedAgain = moveVisible(recovered, 0.375);
    const resumed = await read('render-stream', recovered.revision);
    deltaShape(resumed);
    assert.deepEqual(resumed.upsert.map(e => e.id), [changedAgain]);
    assert.throws(() => applyRenderPacket(first, resumed));
    assert.deepEqual(withoutRevision(applyRenderPacket(recovered, resumed)), await read('render'));
    process.stdout.write(JSON.stringify({
        exact_resync:true, recovered_delta:true, old_base_refused:true, sparse_upserts:delta.upsert.length,
    }));
} finally {
    await backend.close();
}
"""


@unittest.skipUnless(os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "private pinned archived backend required")
class ArchivedRenderResync(unittest.TestCase):
    def test_real_nonempty_delta_and_eviction_then_exact_full_resync(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            with Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]).open("rb") as source:
                data = source.read(MAX_ARCHIVE + 1)
            self.assertLessEqual(len(data), MAX_ARCHIVE)
            self.assertEqual(hashlib.sha256(data).hexdigest(), ARCHIVE_HASH)
            with zipfile.ZipFile(io.BytesIO(data)) as archive:
                for name in archive.namelist():
                    match = re.fullmatch(r"SimuMonde-v0\.4\.126/((?:src|outils)/[a-z][a-z0-9-]*\.mjs)", name)
                    if match:
                        target = root / match[1]
                        target.parent.mkdir(exist_ok=True)
                        target.write_bytes(archive.read(name))
            output = subprocess.run(
                ["node", "--input-type=module", "-e", NODE], cwd=root,
                capture_output=True, timeout=20, check=False,
                env={key: value for key, value in os.environ.items() if not key.upper().startswith("NODE_")},
            )
            # Never include whole historical packets or resident values in reports.
            self.assertEqual(output.returncode, 0, "private archive HTTP render resync verification failed")
            self.assertEqual(json.loads(output.stdout), {
                "exact_resync": True, "recovered_delta": True, "old_base_refused": True,
                "sparse_upserts": 1,
            })


if __name__ == "__main__":
    unittest.main()
