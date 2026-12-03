"""Exercise deterministic source export and a real isolated offline Rust consumer."""

import hashlib
import io
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import unittest

REPO = Path(__file__).resolve().parents[2]
SCRIPT = REPO / "scripts" / "package-native-core-sdk.py"


def call(*args):
    return subprocess.run([sys.executable, SCRIPT, *args], capture_output=True, timeout=180)


@unittest.skipUnless(shutil.which("rustup") and shutil.which("git"),
                     "requires a checkout and preinstalled Rust 1.100.1")
class NativeSdk(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        rust = subprocess.run(
            ["rustup", "run", "1.100.1", "rustc", "-V"], capture_output=True, timeout=15,
        )
        if rust.returncode:
            raise unittest.SkipTest("requires preinstalled Rust 1.100.1")
        cls.revision = subprocess.check_output(
            ["git", "-C", REPO, "rev-parse", "HEAD"], text=True, timeout=10,
        ).strip()

    def export(self, directory):
        return call("export", "--expect-revision", self.revision, "--output-dir", directory)

    def verify(self, archive):
        return call("verify", archive, "--expect-revision", self.revision)

    def test_exact_source_archive_rebuilds_and_runs_with_only_extracted_dependency(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            exported = self.export(root / "one")
            self.assertEqual(exported.returncode, 0, exported.stderr)
            repeated = self.export(root / "two")
            self.assertEqual(repeated.returncode, 0, repeated.stderr)
            report = json.loads(exported.stdout)
            first = Path(report["archive"])
            second = Path(json.loads(repeated.stdout)["archive"])
            raw = first.read_bytes()
            self.assertEqual(second.read_bytes(), raw)
            self.assertEqual(first.with_suffix(".tar.sha256").read_bytes(),
                             second.with_suffix(".tar.sha256").read_bytes())
            with tarfile.open(first, "r:") as archive:
                names = archive.getnames()
                self.assertEqual(names, sorted(names))
                self.assertEqual(names, report["members"])
                self.assertTrue(all(name.startswith("src/") and name.endswith(".rs")
                                    for name in set(names) - {
                                        "Cargo.toml", "Cargo.lock", "SDK-SOURCE.json", "SHA256SUMS"
                                    }))
                self.assertFalse(any(name.startswith("src/bin/") for name in names))
                self.assertTrue(all(member.isreg() and member.mode == 0o644 and member.mtime == 0
                                    for member in archive))
                crate = tomllib.loads(archive.extractfile("Cargo.toml").read().decode())
                lock = tomllib.loads(archive.extractfile("Cargo.lock").read().decode())
                self.assertFalse(crate["package"]["autobins"])
                self.assertEqual(crate["dependencies"], {})
                self.assertEqual([p["name"] for p in lock["package"]], ["simumonde-core"])
            verified = self.verify(first)
            self.assertEqual(verified.returncode, 0, verified.stderr)
            proof = json.loads(verified.stdout)
            self.assertTrue(proof["verified"])
            self.assertEqual(proof["sha256"], hashlib.sha256(raw).hexdigest())
            self.assertEqual(proof["offline"]["sdk_packages"], ["simumonde-core"])
            self.assertEqual(proof["offline"]["consumer_packages"],
                             ["simumonde-core", "simumonde-sdk-example"])
            self.assertEqual(proof["offline"]["values_after_init_step_reopen_step"], [1, 2, 2, 3])
            self.assertEqual(first.read_bytes(), raw)

    def test_disallows_overwrite_and_even_rehashed_unexpected_member(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            occupied = root / "occupied"
            occupied.mkdir()
            (occupied / "keep").write_bytes(b"untouched")
            overwrite = self.export(occupied)
            self.assertNotEqual(overwrite.returncode, 0)
            self.assertFalse(overwrite.stdout)
            self.assertEqual(sorted(p.name for p in occupied.iterdir()), ["keep"])
            self.assertEqual((occupied / "keep").read_bytes(), b"untouched")
            exported = self.export(root / "original")
            self.assertEqual(exported.returncode, 0, exported.stderr)
            original = Path(json.loads(exported.stdout)["archive"])
            original_bytes = original.read_bytes()
            damaged = root / original.name
            damaged.write_bytes(original_bytes)
            with tarfile.open(damaged, "a", format=tarfile.USTAR_FORMAT) as archive:
                entry = tarfile.TarInfo("unexpected.rs")
                entry.size = 1
                archive.addfile(entry, io.BytesIO(b"x"))
            raw = damaged.read_bytes()
            damaged.with_suffix(".tar.sha256").write_text(
                f"{hashlib.sha256(raw).hexdigest()}  {damaged.name}\n", encoding="ascii",
            )
            rejected = self.verify(damaged)
            self.assertNotEqual(rejected.returncode, 0)
            self.assertFalse(rejected.stdout)
            self.assertIn(b"not the exact canonical archive", rejected.stderr)
            self.assertNotIn(b"Compiling", rejected.stderr)
            self.assertEqual(damaged.read_bytes(), raw)
            self.assertEqual(original.read_bytes(), original_bytes)
