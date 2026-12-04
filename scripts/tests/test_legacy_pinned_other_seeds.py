"""Independent native seed modes use the same verified bare source buffer."""

import hashlib
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import sys
import tempfile
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]
SCRIPT = SCRIPTS / "import-legacy-economy.py"
NODE = shutil.which("node")
CASES = (
    ("--seed-east", ()),
    ("--seed-regional", ("--fresh-local-counters",)),
    *(("--seed-" + mode, ("--known-layout", "v0.4.126-" + mode)) for mode in (
        "paired-production", "paired-cash", "paired-waiting", "paired-households",
        "paired-spent-aid", "paired-aid",
    )),
)


def call(*args, cwd=None):
    return subprocess.run(args, cwd=cwd, capture_output=True, check=False, timeout=30)


class OtherSeedPinGuard(unittest.TestCase):
    def test_all_other_seed_modes_reject_mismatch_before_decode_or_engine(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            source, absent_engine, output = (root / name for name in ("bare.json", "never-run", "fresh.bin"))
            raw = b"not-json"
            source.write_bytes(raw)
            before = source.stat().st_mtime_ns
            for flag, eligibility in CASES:
                with self.subTest(flag=flag):
                    refused = call(sys.executable, SCRIPT, source, "--engine", absent_engine,
                                   "--require-base-sha256", "0" * 64, flag, output, *eligibility)
                    self.assertEqual(refused.returncode, 2)
                    self.assertEqual(refused.stdout, b"")
                    self.assertIn(b"required bare checkpoint pin did not verify", refused.stderr)
                    self.assertNotIn(b"0" * 64, refused.stderr)
                    self.assertFalse(output.exists())
            self.assertEqual((source.read_bytes(), source.stat().st_mtime_ns), (raw, before))

    def test_pin_cannot_broaden_eligibility_or_ignore_a_sidecar(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            source, engine, output = (root / name for name in ("bare.json", "never-run", "fresh.bin"))
            source.write_bytes(b"{}")
            pin = hashlib.sha256(source.read_bytes()).hexdigest()
            base_options = (sys.executable, SCRIPT, source, "--engine", engine, "--require-base-sha256", pin)
            for args in ((), ("--advance-east", output), ("--classify-legacy-source",),
                         ("--seed-paired-cash", output)):
                self.assertEqual(call(*base_options, *args).returncode, 2)
                self.assertFalse(output.exists())
            source.with_suffix(".json.journal").write_bytes(b"")
            rejected = call(*base_options, "--seed-east", output)
            self.assertEqual(rejected.returncode, 2)
            self.assertIn(b"legacy journal present", rejected.stderr)
            self.assertFalse(output.exists())


@unittest.skipUnless(
    NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP") and os.environ.get("SIMUMONDE_LEGACY_IMPORT_BIN"),
    "private pinned archived writer and actual native CLI are required",
)
class ArchivedOtherSeed(unittest.TestCase):
    def test_archived_paired_cash_seed_byte_matches_unpinned_and_never_clobbers(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            support = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))
            ref = support["extract_reference"](Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), root)
            source = root / "paired.json"
            engine = Path(os.environ["SIMUMONDE_LEGACY_IMPORT_BIN"]).resolve()
            generated = call(NODE, "--input-type=module", "-e", """
                import {writeFile} from 'node:fs/promises';
                import {World} from './src/core.mjs';
                const world = new World(6,7341);
                world.treasury=0;
                world.time=29098;
                world.openMarketAccount('market-east');
                await writeFile(process.argv[1], JSON.stringify(world.serialize()));
            """, source, cwd=ref)
            self.assertEqual(generated.returncode, 0, generated.stderr)
            raw = source.read_bytes()
            before = source.stat().st_mtime_ns
            pin = hashlib.sha256(raw).hexdigest()
            pinned, unpinned = root / "pinned.bin", root / "unpinned.bin"
            options = (sys.executable, SCRIPT, source, "--engine", engine,
                       "--known-layout", "v0.4.126-paired-cash", "--seed-paired-cash")
            for dest, guard in ((pinned, ("--require-base-sha256", pin)), (unpinned, ())):
                result = call(*options, dest, *guard)
                self.assertEqual(result.returncode, 0, result.stderr or result.stdout)
            self.assertEqual(pinned.read_bytes(), unpinned.read_bytes())
            saved = pinned.read_bytes()
            self.assertNotEqual(call(*options, pinned, "--require-base-sha256", pin).returncode, 0)
            self.assertEqual(pinned.read_bytes(), saved)
            self.assertEqual((source.read_bytes(), source.stat().st_mtime_ns), (raw, before))

            source.write_bytes(b" " + raw)
            refused = call(*options, root / "mismatch.bin", "--require-base-sha256", pin)
            self.assertEqual(refused.returncode, 2)
            self.assertIn(b"required bare checkpoint pin did not verify", refused.stderr)
            self.assertFalse((root / "mismatch.bin").exists())
