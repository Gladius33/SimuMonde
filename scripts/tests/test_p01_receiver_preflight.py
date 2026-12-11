"""Failures in the standalone recipient must precede all kit execution."""
import json
import runpy
import tempfile
import unittest
from types import SimpleNamespace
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

    def test_receive_refuses_embedded_installer_different_from_trusted_local_copy(self):
        self.assertEqual(TOOL["executable_digest"](self.outer["runtime.tar"],
                                                   self.manifest["target"]), self.expected["binary_sha256"])
        with patch.dict(TOOL["receive"].__globals__, {"load_unpacker": self.fixture_unpacker}), \
                patch("subprocess.run") as run:
            with self.assertRaisesRegex(ValueError, "differs from the trusted local installer"):
                TOOL["receive"](self.kit, self.destination, self.pin, REV)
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

    def test_receive_checks_disposable_executable_bytes_before_smoke(self):
        def wrong_install(trial, members, program):
            trial.mkdir()
            (trial / program).write_bytes(b"not the archived bytes")

        installer = SimpleNamespace(
            write_members=wrong_install, require_linux_host=lambda *args: None,
            smoke=lambda *args: self.fail("must not smoke mismatched staging bytes"),
        )
        with patch.dict(TOOL["receive"].__globals__, {
                "inspect": lambda *args, **kwargs: (self.expected, installer, PROGRAM, self.inner)}):
            with self.assertRaisesRegex(ValueError, "disposable executable disagrees"):
                TOOL["receive"](self.kit, self.destination, self.pin, REV)
        self.assertFalse(self.destination.exists())
