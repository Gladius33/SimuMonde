"""Regression cases for the independently staged two-node Cargo graph."""

from copy import deepcopy
from pathlib import Path
import runpy
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "verify-external-core-consumer.py"
verify_graph = runpy.run_path(str(SCRIPT))["verify_graph"]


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
