"""Canonical versioned layout checks without starting native operators."""
import errno
import io
import os
from pathlib import Path
import runpy
import stat
import subprocess
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import patch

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

    def test_pair_receipt_layout_is_exact_and_preserves_every_previous_layout(self):
        layouts = TOOLS["KIT_LAYOUTS"]
        v5, v6 = layouts[5], layouts[6]
        pair = TOOLS["PAIR_RECEIPT"]
        self.assertEqual(set(v6) - set(v5), {pair})
        self.assertEqual(v6[pair], (0o644, 128 * 1024))
        for version, layout in layouts.items():
            files = {name: name.encode() for name in layout}
            packed = TOOLS["canonical_archive_for"](files, layout)
            self.assertEqual(TOOLS["kit_version"](TOOLS["validate_archive"](packed)), version)
        # A port of the v6 reader is not a valid new kit if a required
        # dependency is missing, even with exact valid member checksums.
        orphan = {name: mode for name, mode in v6.items()
                  if name != "scripts/receive-neutral-world-cut.py"}
        packed = TOOLS["canonical_archive_for"]({name: name.encode() for name in orphan}, orphan)
        with self.assertRaises(ValueError):
            TOOLS["validate_archive"](packed)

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


    @unittest.skipUnless(sys.platform == "linux", "the recipient installer targets Linux")
    def test_installer_publishes_only_complete_exclusive_roots_and_preserves_uncertain_output(self):
        install = TOOLS["install"]
        namespace = install.__globals__
        native_publish = namespace["publish_noreplace"]
        native_fsync = os.fsync
        source = {name: name.encode() for name in TOOLS["KIT_LAYOUTS"][5]}
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            destination = folder / "kit"

            def raced(parent, staged, final):
                os.mkdir(final, dir_fd=parent)
                (destination / "owned-by-other-writer").write_bytes(b"untouched")
                native_publish(parent, staged, final)

            with patch.dict(namespace, {"publish_noreplace": raced}):
                with self.assertRaises(FileExistsError):
                    install(source, destination)
            self.assertEqual(list(destination.iterdir()), [destination / "owned-by-other-writer"])
            self.assertEqual((destination / "owned-by-other-writer").read_bytes(), b"untouched")
            moved = folder / "existing"
            destination.rename(moved)

            def fails_after_rename(fd):
                if os.path.samestat(os.fstat(fd), folder.stat()) and destination.is_dir():
                    raise OSError(errno.EIO, "simulated parent sync failure")
                native_fsync(fd)

            with patch.object(os, "fsync", side_effect=fails_after_rename):
                with self.assertRaises(TOOLS["InstallationUncertain"]):
                    install(source, destination)
            actual = {f.relative_to(destination).as_posix(): f.read_bytes()
                      for f in destination.rglob("*") if f.is_file()}
            self.assertEqual(actual, source)
            self.assertEqual(stat.S_IMODE(destination.stat().st_mode), 0o700)
            self.assertEqual(stat.S_IMODE((destination / "QUICKSTART.md").stat().st_mode), 0o644)
            self.assertEqual(stat.S_IMODE((destination / TOOLS["BINARIES"]["navigation"]).stat().st_mode), 0o755)
            self.assertEqual(sorted(f.name for f in folder.iterdir()), ["existing", "kit"])

    @unittest.skipUnless(sys.platform == "linux", "the recipient installer targets Linux")
    def test_installer_interruption_and_replaced_parent_cannot_report_success(self):
        install = TOOLS["install"]
        namespace = install.__globals__
        native_publish = namespace["publish_noreplace"]
        source = {name: name.encode() for name in TOOLS["KIT_LAYOUTS"][5]}
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            original = folder / "recipient"
            original.mkdir()
            destination = original / "kit"
            script = """
import os
from pathlib import Path
import runpy
import sys
install = runpy.run_path(sys.argv[1])["install"]
tools = install.__globals__
tools["publish_noreplace"] = lambda *args: os._exit(73)
install({n: n.encode() for n in tools["KIT_LAYOUTS"][5]}, Path(sys.argv[2]))
"""
            result = subprocess.run(
                [sys.executable, "-B", "-c", script,
                 str(SCRIPTS / "install-native-neutral-successor.py"), str(destination)],
                check=False, capture_output=True, timeout=15)
            self.assertEqual(result.returncode, 73, result.stderr)
            self.assertEqual(result.stdout, b"")
            self.assertFalse(destination.exists())
            self.assertEqual(len(list(original.glob(".simumonde-stage-*"))), 1)

            renamed = folder / "retired-recipient"

            def moved_after_rename(parent, staged, final):
                native_publish(parent, staged, final)
                original.rename(renamed)
                original.mkdir()
                (original / "unrelated").write_bytes(b"untouched")

            with patch.dict(namespace, {"publish_noreplace": moved_after_rename}):
                with self.assertRaises(TOOLS["InstallationUncertain"]):
                    install(source, destination)
            self.assertFalse(destination.exists())
            self.assertEqual((original / "unrelated").read_bytes(), b"untouched")
            self.assertEqual((renamed / "kit" / "QUICKSTART.md").read_bytes(), source["QUICKSTART.md"])
