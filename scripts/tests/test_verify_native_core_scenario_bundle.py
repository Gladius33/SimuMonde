"""Regression cases for the shipped core-only Cargo graph and artifact guard."""

from copy import deepcopy
import json
from pathlib import Path
import runpy
import unittest
from unittest.mock import patch

SCRIPTS = Path(__file__).resolve().parents[1]
TOOLS = runpy.run_path(str(SCRIPTS / "export-native-headless.py"))
SELECTION = TOOLS["SELECTIONS"]["core"]
CORE_ID = "path+file:///synthetic/core#simumonde-core@0.1.0"


def artifact(kind, name, **changes):
    return {
        "package_id": CORE_ID, "target": {"kind": [kind], "name": name},
        "features": [], "fresh": False, "profile": {"test": False},
    } | changes


class CoreOnlyArtifacts(unittest.TestCase):
    def test_exact_clean_core_library_and_scenario_are_required(self):
        library = artifact("lib", "simumonde_core")
        scenario = artifact("bin", "simumonde-scenario")
        check = TOOLS["assert_isolated_core_artifacts"]
        check([library, scenario], CORE_ID)
        for label, sequence in (
            ("other package", [library, scenario, artifact("lib", "simumonde_agents",
                package_id="agents")]),
            ("other binary", [library, scenario, artifact("bin", "simumonde-navigation-http")]),
            ("build script", [library, scenario, artifact("custom-build", "build-script-build")]),
            ("feature", [library, artifact("bin", "simumonde-scenario", features=["economy"])]),
            ("cache reuse", [library, artifact("bin", "simumonde-scenario", fresh=True)]),
            ("test", [library, artifact("bin", "simumonde-scenario", profile={"test": True})]),
            ("duplicate", [library, scenario, scenario]),
            ("missing library", [scenario]),
        ):
            with self.subTest(label=label), self.assertRaisesRegex(ValueError, "core-only"):
                check(sequence, CORE_ID)


class CoreOnlyResolvedGraph(unittest.TestCase):
    def test_only_the_reachable_root_with_no_features_is_allowed(self):
        check = TOOLS["cargo_inventory"]
        version = TOOLS["audit_inventory"](SELECTION)[0]["version"]
        unrelated = "path+file:///synthetic/unused#simumonde-agents@0.1.0"
        metadata = {
            "packages": [
                {"id": CORE_ID, "name": "simumonde-core", "version": version, "source": None,
                 "targets": [{"name": "simumonde-scenario", "kind": ["bin"]}]},
                {"id": unrelated, "name": "simumonde-agents", "version": version,
                 "source": None, "targets": []},
            ],
            "resolve": {
                "root": CORE_ID,
                "nodes": [
                    {"id": CORE_ID, "features": [], "deps": []},
                    {"id": unrelated, "features": ["economy"], "deps": []},
                ],
            },
        }

        def inventory(document):
            with patch.dict(check.__globals__, {"run": lambda *args, **kwargs: json.dumps(document)}):
                return check(SELECTION, "x86_64-unknown-linux-gnu", {}, CORE_ID, ["bin"])

        self.assertEqual(inventory(metadata), [{
            "name": "simumonde-core", "version": version, "origin": "workspace",
            "features": [], "dependencies": [],
        }])
        for label in ("reachable optional domain", "extra core feature", "non-workspace origin",
                      "renamed target", "wrong root"):
            with self.subTest(label=label):
                altered = deepcopy(metadata)
                if label == "reachable optional domain":
                    altered["resolve"]["nodes"][0]["deps"] = [{"pkg": unrelated}]
                elif label == "extra core feature":
                    altered["resolve"]["nodes"][0]["features"] = ["physiology"]
                elif label == "non-workspace origin":
                    altered["packages"][0]["source"] = "registry+synthetic"
                elif label == "renamed target":
                    altered["packages"][0]["targets"][0]["name"] = "other"
                else:
                    altered["resolve"]["root"] = unrelated
                with self.assertRaises(ValueError):
                    inventory(altered)
