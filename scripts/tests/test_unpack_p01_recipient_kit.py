"""Small format oracles; the native acceptance is exercised separately in CI."""
import hashlib
import importlib.util
import io
import json
from pathlib import Path
import tempfile
import unittest
import zipfile


SCHEMA = "simumonde-p01-recipient-kit-v1"
REV = "1" * 40
SOURCE = Path(__file__).resolve().parents[1] / "unpack-p01-recipient-kit.py"
SPEC = importlib.util.spec_from_file_location("unpack_p01", SOURCE)
KIT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(KIT)


def member_digest(raw):
    return hashlib.sha256(raw).hexdigest()


def fixture(target=None):
    files = {
        "INSTALL.txt": b"Inspect only.\n",
        "install-p01-runtime.py": b"print('offline inspection does not run this')\n",
        "runtime.tar": b"bounded opaque runtime fixture, not executed or unpacked\n",
    }
    manifest = {
        "schema": SCHEMA, "revision": REV, "target": target or KIT.native_target(),
        "installer_sha256": member_digest(files["install-p01-runtime.py"]),
        "instructions_sha256": member_digest(files["INSTALL.txt"]),
        "runtime_sha256": member_digest(files["runtime.tar"]),
    }
    files["KIT.json"] = json.dumps(manifest, separators=(",", ":"), sort_keys=True).encode("ascii") + b"\n"
    return manifest, files


def zip_fixture(files, names=None, linked=False):
    stream = io.BytesIO()
    with zipfile.ZipFile(stream, "w", allowZip64=False) as z:
        for name in sorted(files) if names is None else names:
            info = zipfile.ZipInfo(name, (1980, 1, 1, 0, 0, 0))
            info.create_system = 3
            info.create_version = info.extract_version = 20
            info.external_attr = (0o120777 if linked and name == "INSTALL.txt" else 0o100644) << 16
            z.writestr(info, files[name])
    return stream.getvalue()


class InspectVerifiedKit(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.path = self.root / "kit.zip"

    def verify(self, raw, expected=None, revision=REV):
        self.path.write_bytes(raw)
        digest = member_digest(raw) if expected is None else expected
        return KIT.verify_kit(self.path, digest, revision)

    def test_exact_members_and_existing_destination(self):
        manifest, files = fixture()
        observed, viewed = self.verify(zip_fixture(files))
        self.assertEqual(observed, manifest)
        self.assertEqual(viewed, files)
        directory = self.root / "inspect"
        KIT.write_members(directory, viewed)
        self.assertEqual({p.name: p.read_bytes() for p in directory.iterdir()}, files)
        with self.assertRaises(FileExistsError):
            KIT.write_members(directory, viewed)

    def test_bad_trust_and_bad_revision(self):
        _, files = fixture()
        raw = zip_fixture(files)
        with self.assertRaisesRegex(ValueError, "SHA-256 mismatch"):
            self.verify(raw, expected="0" * 64)
        with self.assertRaisesRegex(ValueError, "revision mismatch"):
            self.verify(raw, revision="2" * 40)

    def test_rehashed_metadata_and_layout_do_not_admit_extras(self):
        _, files = fixture()
        cases = (
            (zip_fixture(files, linked=True), "invalid ZIP member metadata"),
            (zip_fixture(files, names=list(reversed(sorted(files)))), "member set/order"),
            (zip_fixture(files) + b"trailing", "noncanonical ZIP layout"),
        )
        for raw, message in cases:
            with self.subTest(message=message):
                with self.assertRaisesRegex(ValueError, message):
                    self.verify(raw)

    def test_wrong_target_and_inner_member_with_valid_outer_digest(self):
        _, files = fixture(target="not-a-native-platform")
        with self.assertRaisesRegex(ValueError, "native machine"):
            self.verify(zip_fixture(files))
        _, files = fixture()
        files["runtime.tar"] += b"modified"
        with self.assertRaisesRegex(ValueError, "digest mismatch"):
            self.verify(zip_fixture(files))

    def test_noncanonical_inner_manifest_rejected(self):
        _, files = fixture()
        files["KIT.json"] = b" " + files["KIT.json"]
        with self.assertRaisesRegex(ValueError, "noncanonical KIT.json"):
            self.verify(zip_fixture(files))


if __name__ == "__main__":
    unittest.main()
