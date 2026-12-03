"""Private archive oracle for the narrow native renderer visibility contract."""

import importlib.util
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "fixtures" / "renderer-visibility-v0.4.126.tsv"
NODE = r"""
import assert from 'node:assert/strict';
import { World } from './src/core.mjs';
import { renderFrame } from './src/render-adapter.mjs';

const world = new World(8,7341);
const points = [
  [1900,700],[1900.125,700],[1720,1240],[1720.125,1240],
  [1000,700],[100,700],[1900,700.125],[1000,1600],
];
for (const [slot,[x,y]] of points.entries()) {
  world.x[slot]=world.goalX[slot]=x;
  world.y[slot]=world.goalY[slot]=y;
}
const table = process.argv[1].trim().split('\n').slice(1);
for (const row of table) {
  const [ox,oy,limit,ids] = row.trim().split('\t');
  world.setPlayer(Number(ox),Number(oy));
  const before = JSON.stringify(world.serialize());
  const frame = renderFrame(world,'synthetic',Number(limit));
  assert.deepEqual(frame.entities.map(item=>item.id),ids==='-'?[]:ids.split(',').map(Number));
  for (const entity of frame.entities) {
    assert.deepEqual([entity.x,entity.z],points[entity.id-1]);
  }
  assert.equal(frame.tick,0);
  assert.equal(JSON.stringify(world.serialize()),before);
}
for (const count of [0,501]) assert.throws(()=>renderFrame(world,'synthetic',count));
process.stdout.write(String(table.length));
"""


@unittest.skipUnless(os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "private reference not supplied")
class ArchivedRendererVisibility(unittest.TestCase):
    def test_pinned_adapter_matches_synthetic_boundary_and_order_oracle(self):
        spec = importlib.util.spec_from_file_location(
            "archive_reference", ROOT / "scripts" / "verify-reference-browser.py"
        )
        archive = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(archive)
        with tempfile.TemporaryDirectory() as directory:
            reference = archive.extract_reference(
                Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), Path(directory)
            )
            result = subprocess.run(
                ["node", "--input-type=module", "-e", NODE, FIXTURE.read_text(encoding="utf-8")],
                cwd=reference, capture_output=True, timeout=15, check=False,
                env={key: value for key, value in os.environ.items()
                     if not key.upper().startswith("NODE_")},
            )
        self.assertEqual(result.returncode, 0, "private archived visibility oracle failed")
        self.assertEqual(result.stdout, b"4")
