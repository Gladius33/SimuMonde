"""Canonical versioned layout checks without starting native operators."""
import io
from pathlib import Path
import runpy
import tarfile
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]
TOOLS = runpy.run_path(str(SCRIPTS / "install-native-neutral-successor.py"))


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
