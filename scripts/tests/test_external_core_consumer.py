"""Regression cases for the independent Cargo graph and verified SDK identity."""

from copy import deepcopy
import hashlib
import io
from pathlib import Path
import runpy
import tarfile
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "verify-external-core-consumer.py"
consumer = runpy.run_path(str(SCRIPT))
verify_graph = consumer["verify_graph"]
verified_sdk_files = consumer["verified_sdk_files"]
SDK = runpy.run_path(str(SCRIPT.with_name("package-native-core-sdk.py")))



class ExternalGraph(unittest.TestCase):
    def test_rejects_graph_feature_or_manifest_regression(self):
        with tempfile.TemporaryDirectory() as path:
            demo, core = Path(path) / "external", Path(path) / "sdk" / "core"
            sample = {
                "packages": [
                    {"name": "external-signal-demo", "id": "demo", "source": None,
                     "manifest_path": str(demo / "Cargo.toml")},
                    {"name": "simumonde-core", "id": "core", "source": None,
                     "manifest_path": str(core / "Cargo.toml")},
                ],
                "workspace_root": str(demo),
                "workspace_members": ["demo"],
                "resolve": {"root": "demo", "nodes": [
                    {"id": "demo", "features": [], "dependencies": ["core"], "deps": [{
                        "name": "simumonde_core", "pkg": "core",
                        "dep_kinds": [{"kind": None, "target": None}],
                    }]},
                    {"id": "core", "features": [], "dependencies": [], "deps": []},
                ]},
            }
            self.assertEqual(verify_graph(sample, demo, core), ("demo", "core"))
            for case in ("module-in-sdk-workspace", "reversed-core-edge", "wrong-sdk-path",
                         "enabled-core-feature", "build-edge", "third-package"):
                with self.subTest(case=case):
                    altered = deepcopy(sample)
                    app, library = altered["resolve"]["nodes"]
                    if case == "module-in-sdk-workspace":
                        altered["workspace_members"].append("core")
                    elif case == "reversed-core-edge":
                        library["dependencies"].append("demo")
                    elif case == "wrong-sdk-path":
                        altered["packages"][1]["manifest_path"] = str(Path(path) / "Cargo.toml")
                    elif case == "enabled-core-feature":
                        library["features"].append("domain")
                    elif case == "build-edge":
                        app["deps"][0]["dep_kinds"][0]["kind"] = "build"
                    else:
                        altered["packages"].append({"name": "third", "id": "third"})
                    with self.assertRaises(ValueError):
                        verify_graph(altered, demo, core)


class SdkIdentity(unittest.TestCase):
    def test_consumes_only_the_verified_inventory_and_bytes(self):
        files = {"Cargo.toml": b"manifest", "Cargo.lock": b"lock",
                 "SDK-SOURCE.json": b"source", "src/lib.rs": b"library"}
        raw, expected = SDK["canonical_archive"](files)
        report = {"sha256": hashlib.sha256(raw).hexdigest(),
                  "bytes": len(raw), "members": sorted(expected)}
        portable_source = SDK["PORTABLE_SOURCE"]
        self.assertEqual(verified_sdk_files(raw, report, portable_source), expected)

        replaced = raw[:-1] + b"!"
        with self.assertRaisesRegex(ValueError, "bytes changed"):
            verified_sdk_files(replaced, report, portable_source)
        missing = dict(report, members=sorted(expected.keys() - {"src/lib.rs"}))
        with self.assertRaisesRegex(ValueError, "lacks library"):
            verified_sdk_files(raw, missing, portable_source)

        stream = io.BytesIO()
        with tarfile.open(fileobj=stream, mode="w") as archive:
            for name in [*expected, "src/lib.rs"]:
                item = tarfile.TarInfo(name)
                item.size = len(expected[name])
                archive.addfile(item, io.BytesIO(expected[name]))
        duplicate = stream.getvalue()
        with self.assertRaisesRegex(ValueError, "noncanonical SDK member"):
            verified_sdk_files(duplicate, dict(report, sha256=hashlib.sha256(duplicate).hexdigest(),
                                               bytes=len(duplicate)), portable_source)
