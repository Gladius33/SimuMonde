"""Canonical versioned layout checks without starting native operators."""
import io
from pathlib import Path
import runpy
import tarfile
import tempfile
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]
TOOLS = runpy.run_path(str(SCRIPTS / "install-native-neutral-successor.py"))
PACKAGE = runpy.run_path(str(SCRIPTS / "package-native-neutral-successor.py"))


class NeutralCapacityKitLayout(unittest.TestCase):
    def test_capacity_layout_adds_only_one_known_path_and_still_accepts_v4(self):
        v4, v5 = [TOOLS["KIT_LAYOUTS"][version] for version in (4, 5)]
        capacity_script = TOOLS["CAPACITY_FORK"]
        self.assertEqual(set(v5) - set(v4), {capacity_script})
        source = {name: name.encode() for name in v4}
        older = TOOLS["canonical_archive_for"](source, v4)
        self.assertEqual(TOOLS["validate_archive"](older), source)
        self.assertEqual(TOOLS["kit_version"](TOOLS["validate_archive"](older)), 4)
        added = source | {capacity_script: b"capacity-fork-fixture"}
        latest = TOOLS["canonical_archive"](added)
        self.assertEqual(TOOLS["validate_archive"](latest), added)
        self.assertEqual(TOOLS["kit_version"](TOOLS["validate_archive"](latest)), 5)

        wrong = added | {"scripts/alternate-unrecognized.py": b"not in kit"}
        repinned = TOOLS["canonical_archive_for"](
            wrong, v5 | {"scripts/alternate-unrecognized.py": (0o644, 1024)})
        with self.assertRaises(ValueError):
            TOOLS["validate_archive"](repinned)
        with tarfile.open(fileobj=io.BytesIO(latest), mode="r:") as archive:
            members = archive.getmembers()
        self.assertEqual([m.name for m in members], sorted(set(v5) | {"SHA256SUMS"}))

    def test_kit_outputs_are_preflighted_and_linked_bytes_are_never_removed_on_uncertainty(self):
        with tempfile.TemporaryDirectory() as work:
            # Production canonicalizes each parent (e.g. /var on macOS and
            # a junction in a runner temp path). Compare canonical names.
            folder = Path(work).resolve(strict=True)
            archive, installer = folder / "recipient.tar", folder / "install.py"
            bundle, script = b"fixture archive", b"fixture installer"
            outputs = [(archive, bundle), (installer, script)]
            installer.write_bytes(b"existing installer")
            with self.assertRaises((OSError, ValueError)):
                PACKAGE["publish_outputs"](outputs)
            self.assertFalse(archive.exists())
            self.assertEqual(installer.read_bytes(), b"existing installer")
            installer.unlink()

            with self.assertRaises((OSError, ValueError)):
                PACKAGE["publish_outputs"]([(archive, bundle), (archive, script)])
            self.assertFalse(archive.exists())

            publish_native = PACKAGE["PUBLICATION"]["publish_exact_neutral_file"]

            def raced(path, body, *, staging_prefix):
                if path == installer:
                    path.write_bytes(b"someone else's published installer")
                publish_native(path, body, staging_prefix=staging_prefix)

            with self.assertRaises(PACKAGE["PackagePublicationUncertain"]) as caught:
                PACKAGE["publish_outputs"](outputs, publish=raced)
            self.assertEqual(caught.exception.confirmed, 1)
            self.assertEqual(archive.read_bytes(), bundle)
            self.assertEqual(installer.read_bytes(), b"someone else's published installer")
            archive.unlink()
            installer.unlink()

            def incomplete_ack(path, body, *, staging_prefix):
                publish_native(path, body, staging_prefix=staging_prefix)
                raise PACKAGE["PUBLICATION"]["PublicationUncertain"]("test only")

            with self.assertRaises(PACKAGE["PackagePublicationUncertain"]) as caught:
                PACKAGE["publish_outputs"](outputs, publish=incomplete_ack)
            self.assertEqual(caught.exception.confirmed, 0)
            self.assertEqual(archive.read_bytes(), bundle)
            self.assertFalse(installer.exists())
            archive.unlink()

            PACKAGE["publish_outputs"](outputs)
            self.assertEqual(archive.read_bytes(), bundle)
            self.assertEqual(installer.read_bytes(), script)
            self.assertEqual(sorted(x.name for x in folder.iterdir()), ["install.py", "recipient.tar"])
