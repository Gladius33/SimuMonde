#!/usr/bin/env python3
"""Compare the native local yield preview with the pinned archived manifest."""
import argparse
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import tempfile

SCRIPTS = Path(__file__).resolve().parent
ORACLE = r"""
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {World} from './src/core.mjs';
import {normalizeMod} from './src/mod-sdk.mjs';
const file=JSON.parse(await readFile('./mods/apiculture.json','utf8'));
const valid=normalizeMod(file);
assert.deepEqual([valid.api,valid.id,valid.name,valid.version,valid.economy.farm_yield_multiplier],
 [1,'simumonde.apiculture','Apiculture et pollinisation','0.1.0',1.5]);
const world=new World(250,7341), baseline=new World(250,7341);
world.plugin(file);
const before=JSON.stringify(world.serialize());
assert.throws(()=>world.plugin({...file, economy:{farm_yield_multiplier:2.1}}));
assert.throws(()=>world.plugin({...file, version:'01.0.0'}));
assert.equal(JSON.stringify(world.serialize()),before);
assert.equal(world.jobs[1],4);
for(const value of [baseline,world]){
 value.time=29100;
 value._economy(value.time);
}
assert.deepEqual([baseline.production,world.production],[2,3]);
process.stdout.write('archived-selection-and-invalid-state-confirmed');
"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", required=True, type=Path)
    parser.add_argument("--browser", required=True, type=Path)
    parser.add_argument("--bin-dir", required=True, type=Path)
    options = parser.parse_args()
    spec = importlib.util.spec_from_file_location(
        "archive_reference", SCRIPTS / "verify-reference-browser.py"
    )
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    env = {key: value for key, value in os.environ.items() if not key.upper().startswith("NODE_")}
    try:
        with tempfile.TemporaryDirectory(prefix="simumonde-farm-mod-browser-") as directory:
            reference = module.extract_reference(options.archive, Path(directory))
            archived = subprocess.run(
                ["node", "--input-type=module", "-e", ORACLE], cwd=reference,
                env=env, capture_output=True, timeout=15, check=False,
            )
            if archived.returncode or archived.stdout != b"archived-selection-and-invalid-state-confirmed":
                raise ValueError("pinned historical mod or production oracle failed")
            native = subprocess.run(
                ["node", str(SCRIPTS / "fixtures/native-farm-mod-browser.mjs"),
                 str(options.browser.resolve()), str(options.bin_dir.resolve()),
                 str(reference / "mods/apiculture.json")],
                env=env, stdout=subprocess.PIPE, timeout=45, check=False,
            )
            if native.returncode:
                raise ValueError("native browser profile preview failed")
            print(json.dumps({"archived": {"baseline": 2, "apiculture": 3, "invalidRejected": True},
                              "native": json.loads(native.stdout)}, sort_keys=True))
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        parser.exit(1, f"farm mod acceptance failed: {error}\n")


if __name__ == "__main__":
    main()
