import importlib.util
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from study_inputs import MANIFEST, REVISION, SCHEMA, WORKBOOK_SHA, digest, snapshot_data

spec = importlib.util.spec_from_file_location("study", Path(__file__).with_name("p01-study.py"))
study = importlib.util.module_from_spec(spec)
spec.loader.exec_module(study)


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
            try:
                (root / "link.json").symlink_to(outside)
            except (OSError, NotImplementedError):
                return  # the traversal rejection above still runs on all hosts
            (root / MANIFEST).write_text(json.dumps({**base, "files": [["link.json", digest(b"{}")]]}))
            with self.assertRaises(ValueError):
                snapshot_data(root, Path(work) / "escape")


    def test_receipt_digest_and_no_clobber(self):
        with TemporaryDirectory() as work:
            dest = Path(work) / "study.json"
            request = SCHEMA + b"profile\tfake\n"
            output = (study.RESULT_HEADER + b"clinical-use-unsupported\n1\n2\n3\n")
            body = study.receipt(request, output, {key: "1" * 64 for key in study.IDENTITIES})
            raw = study.canonical(body)
            study.capture_file(dest, raw)
            self.assertEqual(study.read_receipt(dest), (body, request, output))
            with self.assertRaises(FileExistsError):
                study.capture_file(dest, b"overwrite")
            self.assertEqual(dest.read_bytes(), raw)
            body["result_sha256"] = "0" * 64
            dest.write_bytes(study.canonical(body))
            with self.assertRaises(ValueError):
                study.read_receipt(dest)

    def test_untrusted_manifests_do_not_start_the_adapter(self):
        with TemporaryDirectory() as work:
            root = Path(work)
            rust, pulse, assets = (root / p for p in ("rust", "pulse", "data"))
            for binary in (rust, pulse):
                binary.write_text("not executable")
            with self.assertRaisesRegex(ValueError, "executables do not match"):
                study.run_study(rust, pulse, assets, {key: "1" * 64 for key in study.IDENTITIES},
                                SCHEMA)



if __name__ == "__main__":
    unittest.main()
