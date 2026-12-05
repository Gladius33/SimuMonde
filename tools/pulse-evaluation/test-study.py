import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from study_inputs import MANIFEST, REVISION, WORKBOOK_SHA, digest, snapshot_data


class InputSnapshot(unittest.TestCase):
    def test_hash_verified_snapshot_isolated_from_unlisted_and_changed_assets(self):
        with TemporaryDirectory() as work:
            root = Path(work) / "provider"
            root.mkdir()
            asset = root / "legit.json"
            asset.write_bytes(b"{}")
            (root / "unlisted.json").write_bytes(b"untrusted")
            body = json.dumps({"source_revision": REVISION, "source_workbook_sha256": WORKBOOK_SHA,
                               "files": [["legit.json", digest(b"{}")]]}).encode()
            (root / MANIFEST).write_bytes(body)
            dest = Path(work) / "snapshot"
            self.assertEqual(snapshot_data(root, dest), (digest(body), 1))
            self.assertFalse((dest / "unlisted.json").exists())
            asset.write_bytes(b"tampered")
            self.assertEqual((dest / asset.name).read_bytes(), b"{}")
            with self.assertRaises(ValueError):
                snapshot_data(root, Path(work) / "bad")

    def test_manifest_paths_and_symlink_are_not_admitted(self):
        with TemporaryDirectory() as work:
            root = Path(work) / "provider"
            root.mkdir()
            base = {"source_revision": REVISION, "source_workbook_sha256": WORKBOOK_SHA}
            for i, name in enumerate(("../outside.json", "/outside.json", "x//file.json", "x\\file.json")):
                (root / MANIFEST).write_text(json.dumps({**base, "files": [[name, "a" * 64]]}))
                with self.assertRaises(ValueError):
                    snapshot_data(root, Path(work) / f"bad{i}")
            outside = Path(work) / "outside.json"
            outside.write_text("{}")
            (root / "link.json").symlink_to(outside)
            (root / MANIFEST).write_text(json.dumps({**base, "files": [["link.json", digest(b"{}")]]}))
            with self.assertRaises(ValueError):
                snapshot_data(root, Path(work) / "escape")


if __name__ == "__main__":
    unittest.main()
