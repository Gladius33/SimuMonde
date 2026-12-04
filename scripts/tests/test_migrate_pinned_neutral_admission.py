"""The neutral migration publishes only a verified native projection."""
import hashlib
import json
import os
from pathlib import Path
import runpy
import stat
import subprocess
import sys
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
SCRIPT = HERE.parent / "migrate-pinned-legacy-neutral-admission.py"


def pin(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def fixture():
    support = runpy.run_path(str(HERE / "test_export_legacy_game_queue.py"))
    doc = support["fixture"]()
    doc["time"] = 28801
    doc["arrays"]["x"] = [832, 827, 825]
    doc["arrays"]["y"] = [853, 853, 852]
    doc["capacityOverrides"] = [["market", 1]]
    doc["admissionWaiting"] = [["market", [[2, 28800], [1, 28800.5, 28801]]]]
    return doc


@unittest.skipUnless(sys.platform.startswith("linux") and os.environ.get("SIMUMONDE_NEUTRAL_ADMISSION_BIN"),
                     "actual standalone native Linux venue binary required")
class MigratePinnedAdmission(unittest.TestCase):
    def test_pinned_venue_migrations_reopen_and_never_clobber_the_original(self):
        binary = Path(os.environ["SIMUMONDE_NEUTRAL_ADMISSION_BIN"]).resolve()
        expected_bin = pin(binary)
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, out = folder / "private-v3.json", folder / "new.bin"
            raw = json.dumps(fixture()).encode()
            source.write_bytes(raw)

            def migrate(target, source_sha=pin(source), native_sha=expected_bin):
                return subprocess.run(
                    [sys.executable, SCRIPT, source, target, "--known-layout", "v0.4.126-base",
                     "--place", "market", "--source-sha256", source_sha,
                     "--native-bin", binary, "--native-sha256", native_sha],
                    capture_output=True, check=False, timeout=30,
                )

            for args in ((out, "0" * 64), (out, pin(source), "1" * 64)):
                denied = migrate(*args)
                self.assertEqual((denied.returncode, denied.stdout), (2, b""))
                self.assertNotIn(source.name.encode(), denied.stderr)
                self.assertFalse(out.exists())
            staged = migrate(out)
            self.assertEqual(staged.returncode, 0, staged.stderr)
            reopened = subprocess.check_output([binary, "status", out], timeout=10)
            self.assertEqual(reopened, staged.stdout)
            self.assertEqual(reopened.decode().splitlines(), [
                "scope\tneutral-admission-venue", "time\t28801", "load\t1\t1\t0\t2",
                "resident\t0\t832\t853", "resident\t1\t827\t853", "resident\t2\t825\t852",
                "wait\t2\t28800\t28800", "wait\t1\t28800.5\t28801",
            ])
            before = out.read_bytes()
            self.assertEqual(stat.S_IMODE(out.stat().st_mode), 0o600)
            self.assertEqual(migrate(out).returncode, 2)
            self.assertEqual(migrate(source).returncode, 2)
            self.assertEqual(out.read_bytes(), before)
            self.assertEqual(source.read_bytes(), raw)
            self.assertEqual(set(folder.iterdir()), {source, out})
            subprocess.check_output([binary, "set-limit", out, "2"], timeout=10)
            late = subprocess.check_output([binary, "attempt", out, "1", "832", "853", "28802"], timeout=10)
            head = subprocess.check_output([binary, "attempt", out, "2", "832", "852", "28802"], timeout=10)
            self.assertIn(b"movement\t0", late)
            self.assertIn(b"movement\t1", head)
            self.assertEqual(pin(binary), expected_bin)
