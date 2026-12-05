import importlib.util
import io
from pathlib import Path
import tempfile
import unittest
import warnings
import zipfile

spec = importlib.util.spec_from_file_location("kit", Path(__file__).resolve().parents[1] / "p01-offline-kit.py")
kit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(kit)
REV = "a" * 40


def members():
    # Bytes must never be treated as Python code during verification.
    files = {path: b'raise AssertionError("bundle content executed")\n' for path in kit.HELPERS}
    files[kit.ARCHIVE] = b"stub archive for shape tests"
    files[kit.MANIFEST] = kit.canonical(kit.metadata(files, REV))
    return files


class OfflineKit(unittest.TestCase):
    def test_exact_kit_verification_is_nonexecuting_and_binds_expected_revision(self):
        with tempfile.TemporaryDirectory() as work:
            path = Path(work) / "kit.zip"
            files = members()
            canonical = kit.encode(files)
            self.assertEqual(kit.encode(dict(reversed(tuple(files.items())))), canonical)
            path.write_bytes(canonical)
            manifest, parsed = kit.check_kit(path, kit.sha(canonical), REV)
            self.assertEqual(parsed, files)
            self.assertEqual(manifest["members"][kit.ARCHIVE]["sha256"], kit.sha(files[kit.ARCHIVE]))
            for digest, revision in (("0" * 64, REV), (kit.sha(canonical), "b" * 40)):
                with self.assertRaises(ValueError):
                    kit.check_kit(path, digest, revision)

    def test_offline_kit_rejects_extra_duplicate_modified_or_noncanonical_members(self):
        with tempfile.TemporaryDirectory() as work:
            path = Path(work) / "kit.zip"
            files = members()
            stream = io.BytesIO(kit.encode(files))
            with warnings.catch_warnings(), zipfile.ZipFile(stream, "a") as archive:
                warnings.simplefilter("ignore", UserWarning)
                archive.writestr(kit.ARCHIVE, b"duplicate")
            invalid = (
                kit.encode({**files, "../escape": b"no"}),
                kit.encode({**files, kit.HELPERS[0]: b"modified"}),
                kit.encode(files) + b"trailing",
                stream.getvalue(),
            )
            for payload in invalid:
                path.write_bytes(payload)
                with self.assertRaises(ValueError):
                    kit.check_kit(path, kit.sha(payload), REV)


    def test_extract_writes_only_checked_bytes_and_never_clobbers(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            path = folder / "kit.zip"
            data = members()
            payload = kit.encode(data)
            path.write_bytes(payload)
            _, checked = kit.check_kit(path, kit.sha(payload), REV)
            destination = folder / "operator"
            kit.extract_fresh(destination, checked)
            self.assertEqual({p.relative_to(destination).as_posix(): p.read_bytes()
                              for p in destination.rglob("*") if p.is_file()}, data)
            with self.assertRaises(FileExistsError):
                kit.extract_fresh(destination, checked)
            self.assertEqual((destination / kit.MANIFEST).read_bytes(), data[kit.MANIFEST])


if __name__ == "__main__":
    unittest.main()
