"""Only locally authored XML strings; no vendored models or native solver."""
import hashlib
from pathlib import Path
import tempfile
import unittest

import audit_local_cellml_bundle as audit

NS = "http://www.cellml.org/cellml/2.0#"
XL = "http://www.w3.org/1999/xlink"


def model(*imports, body=""):
    inner = "".join(f'<import xlink:href="{name}"/>' for name in imports)
    return (f'<model xmlns="{NS}" xmlns:xlink="{XL}" name="authored">{inner}{body}</model>\n').encode()


class LocalCellmlClosure(unittest.TestCase):
    def setUp(self):
        directory = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.bundle = directory / "bundle"
        self.bundle.mkdir()
        self.pinfile = directory / "pins.json"

    def prepare(self, files, root="main.cellml"):
        for p in self.bundle.iterdir():
            p.unlink()
        for name, value in files.items():
            (self.bundle / name).write_bytes(value)
        self.pinfile.write_bytes(audit.json_bytes({
            "schema": audit.PIN_SCHEMA, "root": root,
            "sha256": {name: hashlib.sha256(raw).hexdigest() for name, raw in files.items()},
        }))

    def test_pinned_local_cellml_orders_the_complete_shared_import_closure(self):
        files = {
            "main.cellml": model("b.cellml", "a.cellml"),
            "a.cellml": model("units.cellml"),
            "b.cellml": model("units.cellml"),
            "units.cellml": model(),
        }
        self.prepare(files)
        report, verified = audit.inspect(self.bundle, self.pinfile)
        self.assertEqual(report["dependency_first"],
                         ["units.cellml", "a.cellml", "b.cellml", "main.cellml"])
        self.assertEqual(report["imports"]["main.cellml"], ["a.cellml", "b.cellml"])
        self.assertEqual(report["payload_bytes"], sum(map(len, files.values())))
        self.assertEqual(verified, files)
        self.assertFalse(report["solver_started"])
        self.assertFalse(report["equations_validated"])
        self.assertFalse(report["distribution_authorized"])

    def test_pinned_local_cellml_refuses_missing_cycles_aliases_extras_and_byte_drift(self):
        for files in (
            {"main.cellml": model("absent.cellml")},
            {"main.cellml": model("b.cellml"), "b.cellml": model("main.cellml")},
            {"main.cellml": model(), "spare.cellml": model()},
            {"main.cellml": model(), "MAIN.cellml": model()},
        ):
            with self.subTest(files=list(files)):
                self.prepare(files)
                with self.assertRaises(ValueError):
                    audit.inspect(self.bundle, self.pinfile)
        self.prepare({"main.cellml": model()})
        changed = self.bundle / "main.cellml"
        changed.write_bytes(changed.read_bytes() + b"\n")
        with self.assertRaises(ValueError):
            audit.inspect(self.bundle, self.pinfile)
        self.prepare({"main.cellml": model()})
        (self.bundle / "unlisted.asset").write_bytes(b"unlisted")
        with self.assertRaises(ValueError):
            audit.inspect(self.bundle, self.pinfile)

    def test_pinned_local_cellml_refuses_nonlocal_urls_entities_alt_encodings_and_base_overrides(self):
        traps = [
            model("https://example.invalid/remote.cellml"),
            model("../other.cellml"),
            model("file:units.cellml"),
            model("units.cellml?version=1"),
            model(body='<component xml:base="https://example.invalid/" name="x"/>'),
            model(body='<include xmlns="http://www.w3.org/2001/XInclude" href="other.cellml"/>'),
            b'<!DOCTYPE model [<!ENTITY x SYSTEM "file:///local">]>' + model(),
            model().decode().encode("utf-16-be"),
            b'<?xml version="1.0" encoding="ISO-8859-1"?>' + model(),
        ]
        for payload in traps:
            with self.subTest(payload=payload):
                self.prepare({"main.cellml": payload})
                with self.assertRaises(ValueError):
                    audit.inspect(self.bundle, self.pinfile)

    def test_pinned_local_cellml_refuses_untrusted_pin_types_and_duplicate_keys(self):
        self.prepare({"main.cellml": model()})
        pins = self.pinfile.read_bytes()
        for raw in (pins.replace(b'"root":', b'"root":"main.cellml","root":'),
                    pins.replace(b'"root":"main.cellml"', b'"root":NaN'),
                    b'{"schema":"simumonde-local-cellml-bundle-pins-v1","root":"main.cellml","sha256":{"main.cellml":false}}'):
            self.pinfile.write_bytes(raw)
            with self.assertRaises(ValueError):
                audit.inspect(self.bundle, self.pinfile)
