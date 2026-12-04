"""A trusted bare source digest gates joined checks and writes from one capture."""

import hashlib
import json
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


def call(*args, cwd=None):
    return subprocess.run(args, cwd=cwd, capture_output=True, check=False, timeout=30)


def handoff(source, engine, pin, *mode, extra=()):
    return call(sys.executable, SCRIPT, source, "--engine", engine, "--known-layout", "v0.4.126-central",
                "--fresh-local-counters", *mode, "--require-base-sha256", pin, *extra)


class BarePinGuard(unittest.TestCase):
    def test_bare_preflight_and_seed_reject_foreign_digest_before_engine(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            main, engine, dest = [root / name for name in ("bare.json", "never-run", "fresh.bin")]
            raw = b'{"v":3}'
            main.write_bytes(raw)
            false_pin = "0" * 64
            verify = handoff(main, engine, false_pin, "--check-regional-town")
            self.assertEqual(verify.returncode, 2)
            result = json.loads(verify.stdout)
            self.assertEqual((result["status"], result["stage"]), ("incompatible", "capture_pins"))
            self.assertNotIn(false_pin.encode(), verify.stdout)
            blocked = handoff(main, engine, false_pin, "--seed-regional-town", dest)
            self.assertEqual(blocked.returncode, 2)
            self.assertEqual(blocked.stdout, b"")
            self.assertIn(b"required bare checkpoint pin did not verify", blocked.stderr)
            self.assertFalse(dest.exists())
            self.assertEqual(main.read_bytes(), raw)

            journal = root / "bare.json.journal"
            journal.write_bytes(b"")
            pinned = hashlib.sha256(raw).hexdigest()
            with_sidecar = handoff(main, engine, pinned, "--check-regional-town")
            self.assertEqual(with_sidecar.returncode, 2)
            self.assertFalse(json.loads(with_sidecar.stdout).get("base_pin_matched", False))
            explicit = handoff(main, engine, pinned, "--check-regional-town", extra=("--legacy-journal", journal))
            self.assertEqual(explicit.returncode, 2)
            self.assertEqual(explicit.stdout, b"")
            self.assertEqual(journal.read_bytes(), b"")


@unittest.skipUnless(
    NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP") and os.environ.get("SIMUMONDE_LEGACY_IMPORT_BIN"),
    "private pinned archived writer and actual native CLI are required",
)
class ArchivedBareHandoff(unittest.TestCase):
    def test_archived_v3_bare_pin_preflight_and_seed_agree_without_reopening_source(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            support = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))
            ref = support["extract_reference"](Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), root)
            base = root / "actual.json"
            engine = Path(os.environ["SIMUMONDE_LEGACY_IMPORT_BIN"]).resolve()
            generated = call(NODE, "--input-type=module", "-e", """
                import {writeFile} from 'node:fs/promises';
                import {World} from './src/core.mjs';
                const world = new World(4, 17);
                world.speed = 2.75;
                world.paused = true;
                await writeFile(process.argv[1], JSON.stringify(world.serialize()));
            """, base, cwd=ref)
            self.assertEqual(generated.returncode, 0, generated.stderr)
            raw = base.read_bytes()
            pin = hashlib.sha256(raw).hexdigest()
            preflight = handoff(base, engine, pin, "--check-regional-town")
            self.assertEqual(preflight.returncode, 0, preflight.stderr or preflight.stdout)
            report = json.loads(preflight.stdout)
            self.assertTrue(report["base_pin_matched"])
            self.assertEqual(report["status"], "compatible")
            self.assertNotIn(pin.encode(), preflight.stdout)
            dest, independent = root / "native.bin", root / "independent.bin"
            positive = handoff(base, engine, pin, "--seed-regional-town", dest)
            self.assertEqual(positive.returncode, 0, positive.stderr)
            normal = call(sys.executable, SCRIPT, base, "--engine", engine, "--known-layout", "v0.4.126-central",
                          "--fresh-local-counters", "--seed-regional-town", independent)
            self.assertEqual(normal.returncode, 0, normal.stderr)
            self.assertEqual(dest.read_bytes(), independent.read_bytes())
            self.assertEqual(base.read_bytes(), raw)
            before = dest.read_bytes()
            base.write_bytes(b" " + raw)
            changed = handoff(base, root / "never-run", pin, "--seed-regional-town", dest)
            self.assertEqual(changed.returncode, 2)
            self.assertIn(b"required bare checkpoint pin did not verify", changed.stderr)
            self.assertEqual(dest.read_bytes(), before)
            self.assertEqual(base.read_bytes(), b" " + raw)
