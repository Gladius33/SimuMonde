"""Reject wrong executable trust inputs before subprocess invocation."""

import hashlib
from pathlib import Path
import runpy
import tempfile
import unittest
from unittest.mock import patch

SCRIPT = Path(__file__).resolve().parents[1] / "smoke-installed-core.py"
api = runpy.run_path(str(SCRIPT))


class InstalledSmoke(unittest.TestCase):
    def test_digest_and_name_are_required_before_spawn(self):
        with tempfile.TemporaryDirectory() as temp, patch("subprocess.run") as run:
            binary = Path(temp) / api["BINARY"]
            binary.write_bytes(b"fixture, not an executable")
            with self.assertRaisesRegex(ValueError, "SHA-256 mismatch"):
                api["smoke"](binary, "0" * 64)
            other = binary.with_name("not-the-scenario")
            binary.rename(other)
            sha = hashlib.sha256(other.read_bytes()).hexdigest()
            with self.assertRaisesRegex(ValueError, "provide the installed"):
                api["smoke"](other, sha)
            run.assert_not_called()

    def test_runs_a_private_copy_of_the_exact_pinned_bytes(self):
        class ReachedSpawn(Exception):
            pass

        with tempfile.TemporaryDirectory() as temp:
            installed = Path(temp) / api["BINARY"]
            contents = b"fixture, read and hash only until mocked spawn"
            installed.write_bytes(contents)
            pin = hashlib.sha256(contents).hexdigest()

            def check_spawn(args, *, cwd, **_):
                staged = Path(args[0])
                self.assertNotEqual(staged, installed)
                self.assertEqual(staged.parent, cwd)
                self.assertEqual(staged.read_bytes(), contents)
                raise ReachedSpawn

            with patch("subprocess.run", side_effect=check_spawn):
                with self.assertRaises(ReachedSpawn):
                    api["smoke"](installed, pin)
            self.assertEqual(installed.read_bytes(), contents)
