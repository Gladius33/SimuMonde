"""Offline digest and exact manifest rejection tests; never run fixture bytes."""
import hashlib
import io
from pathlib import Path
import runpy
import tarfile
import tempfile
import unittest


SCRIPTS = Path(__file__).resolve().parents[1]
VERIFIER = runpy.run_path(str(SCRIPTS / "verify-native-clock-package.py"))
NAMES = VERIFIER["NAMES"]
stage = VERIFIER["stage"]


class StageTest(unittest.TestCase):
    def make_archive(self, p, fault=None):
        data = {f"bin/{name}": b"synthetic " + name.encode() for name in NAMES}
        manifest = b"".join(
            f"{hashlib.sha256(blob).hexdigest()}  {name}\n".encode()
            for name, blob in data.items()
        )
        rows = [*data.items(), ("SHA256SUMS", manifest)]
        if fault == "member":
            name, _ = rows[0]
            rows[0] = name, b"tampered"
        if fault == "extra":
            rows.append(("bin/unlisted", b"unlisted"))
        if fault == "duplicate":
            rows.append(rows[0])
        if fault == "missing":
            rows.pop(0)
        with tarfile.open(p, "w", format=tarfile.USTAR_FORMAT) as tar:
            for name, blob in rows:
                member = tarfile.TarInfo(name)
                member.size = len(blob)
                tar.addfile(member, io.BytesIO(blob))
        return hashlib.sha256(p.read_bytes()).hexdigest()

    def test_exact_package_and_wrong_outer_digest(self):
        with tempfile.TemporaryDirectory() as name:
            path = Path(name)
            archive = path / "clock.tar"
            digest = self.make_archive(archive)
            with self.assertRaisesRegex(ValueError, "archive digest mismatch"):
                stage(archive, "0" * 64, path, "")
            self.assertFalse((path / "bin").exists())
            stage(archive, digest, path, "")
            self.assertEqual(sorted(p.name for p in (path / "bin").iterdir()), sorted(NAMES))

    def test_recomputed_outer_digest_does_not_skip_structure_or_member_checks(self):
        for fault in ("member", "extra", "duplicate", "missing"):
            with self.subTest(fault=fault), tempfile.TemporaryDirectory() as name:
                path = Path(name)
                archive = path / "clock.tar"
                with self.assertRaises(ValueError):
                    stage(archive, self.make_archive(archive, fault), path, "")
                self.assertFalse((path / "bin").exists())
