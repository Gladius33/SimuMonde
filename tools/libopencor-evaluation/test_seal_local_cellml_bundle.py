"""Sealing and receipt verification without native libraries or external files."""
import hashlib
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import unittest

import audit_local_cellml_bundle as audit
import seal_local_cellml_bundle as seal
from test_audit_local_cellml_bundle import model


class SealCellmlClosure(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.bundle = self.root / "source"
        self.bundle.mkdir()
        self.pinfile = self.root / "pins.json"
        self.files = {"model.cellml": model("units.cellml"), "units.cellml": model()}
        for name, payload in self.files.items():
            (self.bundle / name).write_bytes(payload)
        self.pin_raw = audit.json_bytes({
            "schema": audit.PIN_SCHEMA, "root": "model.cellml",
            "sha256": {name: hashlib.sha256(raw).hexdigest() for name, raw in self.files.items()},
        })
        self.pinfile.write_bytes(self.pin_raw)
        self.audit, captured = audit.inspect(self.bundle, self.pinfile)
        self.raw = seal.encode(self.audit, captured)

    def cli(self, source, op, arg):
        return subprocess.run([sys.executable, Path(seal.__file__).resolve(), source,
                               "--pins", self.pinfile, op, arg], capture_output=True,
                              check=False, timeout=15)

    def test_exact_cellml_snapshot_can_be_verified_after_source_tree_is_removed(self):
        one, two = self.root / "one.model", self.root / "two.model"
        for path in (one, two):
            done = self.cli(self.bundle, "--seal-to", path)
            self.assertEqual(done.returncode, 0, done.stderr)
            self.assertEqual(path.read_bytes(), self.raw)
        duplicate = self.cli(self.bundle, "--seal-to", one)
        self.assertEqual(duplicate.returncode, 2, duplicate.stderr)
        self.assertEqual(one.read_bytes(), self.raw)
        for file in self.bundle.iterdir():
            file.unlink()
        self.bundle.rmdir()
        reply = self.cli(one, "--verify-sha256", audit.digest(self.raw))
        self.assertEqual(reply.returncode, 0, reply.stderr)
        report, verified = seal.decode(self.raw, audit.digest(self.raw), self.pin_raw)
        self.assertEqual(report, self.audit)
        self.assertEqual(verified, self.files)

    def test_exact_cellml_snapshot_refuses_rehashed_extras_truncation_or_same_shape_replacement(self):
        variants = [self.raw+b"X", self.raw[:-1], self.raw[:44]+struct.pack("<I", 1_000_000)+self.raw[48:],
                    self.raw[:-6]+b"A"+self.raw[-5:]]
        for damaged in variants:
            with self.subTest(damaged=len(damaged)):
                with self.assertRaises(ValueError):
                    seal.decode(damaged, audit.digest(damaged), self.pin_raw)
        with self.assertRaises(ValueError):
            seal.decode(self.raw, audit.digest(self.raw), self.pin_raw + b"\n")
