"""Failures in the standalone recipient must precede all kit execution."""
import json
import runpy
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from test_p01_standalone_sbom import REV, PROGRAM, fixture, sha

TOOL = runpy.run_path(str(Path(__file__).resolve().parents[1] / "receive-p01-runtime.py"))


class ReceiverPreflight(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.destination = self.root / "install"
        raw, self.outer, self.inner = fixture()
        self.kit = self.root / "kit.zip"
        self.kit.write_bytes(raw)
        self.pin = sha(raw)
        self.manifest = json.loads(self.outer["KIT.json"])
        self.expected = {"target": self.manifest["target"],
                         "runtime_sha256": sha(self.outer["runtime.tar"]),
                         "binary_sha256": sha(self.inner[PROGRAM])}

    def test_receive_checks_pinned_archive_executable_before_any_subprocess(self):
        self.assertEqual(TOOL["executable_digest"](self.outer["runtime.tar"],
                                                   self.manifest["target"]), self.expected["binary_sha256"])
        bad = self.expected | {"binary_sha256": "0" * 64}
        # Use the controlled fixture target even when the test host differs.
        with patch.dict(TOOL["receive"].__globals__, {"load_unpacker": self.fixture_unpacker}), \
                patch("subprocess.run") as run:
            with self.assertRaisesRegex(ValueError, "archive executable disagrees"):
                TOOL["receive"](self.kit, self.destination, self.pin, REV, bad)
            run.assert_not_called()
        self.assertFalse(self.destination.exists())

    def fixture_unpacker(self):
        unpacker = TOOL["load_unpacker"]()
        verify = unpacker.verify_kit
        unpacker.verify_kit = lambda *args: verify(*args, inventory_target=self.manifest["target"])
        return unpacker

    def test_receive_refuses_independent_wrong_installer_pin_before_any_subprocess(self):
        with patch.dict(TOOL["receive"].__globals__, {"load_unpacker": self.fixture_unpacker}), \
                patch("subprocess.run") as run:
            with self.assertRaisesRegex(ValueError, "independently pinned installer"):
                TOOL["receive"](self.kit, self.destination, self.pin, REV, installer_pin="9" * 64)
            run.assert_not_called()
        self.assertFalse(self.destination.exists())
