#!/usr/bin/env python3
"""Regenerate the public numeric arrival trace from the pinned private archive."""
import argparse
import os
from pathlib import Path
import runpy
import subprocess
import tempfile

NODE = r"""
import assert from 'node:assert/strict';
import {World} from './src/core.mjs';
assert.equal(process.versions.node.split('.')[0], '24');
const w = new World(1);
w.x[0] = 1100; w.y[0] = 740;
w.goalX[0] = 1120; w.goalY[0] = 740;
w.activity[0] = 3; w.health[0] = 100; w.hunger[0] = 0;
w.nextDecision.fill(1e9);
console.log('tick\txBits\tyBits\tarrivals\tactivity3\tdestinationSeconds\trestoredSpatial');
for (let i=0;i<2;i++) {
  w.step(.5);
  const m=w._spatial.metrics;
  console.log([w.tickCount,new Uint32Array(w.x.buffer)[0],new Uint32Array(w.y.buffer)[0],
    m.arrivals,m.arrivalsActivity3??0,m.destinationAgentSeconds,
    Number(World.deserialize(w.serialize())._spatial!==undefined)].join('\t'));
}
"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    args = parser.parse_args()
    helper = runpy.run_path(str(Path(__file__).with_name("verify-reference-browser.py")))
    with tempfile.TemporaryDirectory(prefix="simumonde-arrival-reference-") as work:
        source = helper["extract_reference"](args.archive, Path(work))
        env = {k: v for k, v in os.environ.items() if not k.upper().startswith("NODE_")}
        result = subprocess.run(["node", "--input-type=module", "-e", NODE], cwd=source,
                                env=env, capture_output=True, timeout=30, check=False)
        if result.returncode or result.stderr or len(result.stdout.splitlines()) != 3:
            parser.exit(2, "pinned arrival trace could not be collected\n")
        print(result.stdout.decode("ascii"), end="")


if __name__ == "__main__":
    main()
