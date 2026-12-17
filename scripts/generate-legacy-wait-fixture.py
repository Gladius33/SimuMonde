#!/usr/bin/env python3
"""Regenerate the public numeric waiting trace from the pinned private archive."""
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
const w = new World(34);
w.x.fill(9); w.y.fill(5); w.x[33] = 1;
w.goalX.set(w.x); w.goalY.set(w.y); w.goalX[33] = 100;
w.routeCount.fill(0); w.nextDecision.fill(1e9);
w.health.fill(100); w.hunger.fill(0); w.tickCount = 82;
console.log('tick\txBits\tyBits\twaitSeconds\tdestinationSeconds\tdeferred\tblocked');
for (let i=0;i<2;i++) {
  w.step(.5);
  const m=w._spatial.metrics;
  console.log([w.tickCount,new Uint32Array(w.x.buffer)[33],new Uint32Array(w.y.buffer)[33],
    m.waitAgentSeconds,m.destinationAgentSeconds,m.detoursDeferred,m.moveBlocked].join('\t'));
}
"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    args = parser.parse_args()
    helper = runpy.run_path(str(Path(__file__).with_name("verify-reference-browser.py")))
    with tempfile.TemporaryDirectory(prefix="simumonde-wait-reference-") as work:
        source = helper["extract_reference"](args.archive, Path(work))
        env = {k: v for k, v in os.environ.items() if not k.upper().startswith("NODE_")}
        result = subprocess.run(["node", "--input-type=module", "-e", NODE], cwd=source,
                                env=env, capture_output=True, timeout=30, check=False)
        if result.returncode or result.stderr or len(result.stdout.splitlines()) != 3:
            parser.exit(2, "pinned waiting trace could not be collected\n")
        print(result.stdout.decode("ascii"), end="")


if __name__ == "__main__":
    main()
