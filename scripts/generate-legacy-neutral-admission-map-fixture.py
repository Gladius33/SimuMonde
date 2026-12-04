#!/usr/bin/env python3
"""Regenerate the bounded numeric trace for occupancy case 175 from the pinned archive."""
import argparse
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile

PROGRAM = r"""
import assert from 'node:assert/strict';
import {Occupancy} from './src/occupancy.mjs';
const layout = [
  {id:'a', x:10, y:10, w:10, h:10, maxOccupants:1},
  {id:'b', x:40, y:10, w:10, h:10, maxOccupants:1},
];
const state = new Occupancy(layout);
const waiting = () => state.exportWaiting().flatMap(([site, rows]) =>
  rows.map(([slot, first, last]) => [site === 'a' ? 0 : 1, slot, first, last ?? first].join(':'))
).join(',') || '-';
const observe = (label, allowed) => console.log([
  label, [...state.queued].sort((a, b) => a - b).join(',') || '-', waiting(), allowed,
].join('\t'));
console.log('event\tqueued_places\twait_rows\tallowed');
state.moved(0,0,15,15); state.moved(0,0,45,15);
assert.equal(state.admit(1,0,15,15,15,1), false);
assert.equal(state.admit(2,30,15,45,15,2), false);
observe('two-waits', '0');
state.prune(3602); observe('expired-first', '-');
state.restoreWaiting([['a', [[3,2]]], ['b', [[2,2]]]], 5, 3602);
observe('restored', '-');
state.setLimit(0,0); observe('closed-first', '-');
state.moved(45,15,60,15); observe('last-occupant-left', '1');
const allowed = state.admit(2,30,15,45,15,3602);
assert.equal(allowed, true);
state.admitted(2,30,15,45,15); observe('last-request-admitted', '1');
"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    args = parser.parse_args()
    helper = Path(__file__).with_name("verify-reference-browser.py")
    extract = runpy.run_path(str(helper))["extract_reference"]
    with tempfile.TemporaryDirectory() as work:
        ref = extract(args.archive, Path(work))
        subprocess.run(["node", "--test", "--test-name-pattern", "sparse queue index remains consistent",
                        "tests/occupancy.test.mjs"], cwd=ref, check=True, capture_output=True, timeout=30)
        observation = subprocess.run(["node", "--input-type=module", "-e", PROGRAM],
                                     cwd=ref, check=True, capture_output=True, timeout=30)
    sys.stdout.buffer.write(observation.stdout)


if __name__ == "__main__":
    main()
