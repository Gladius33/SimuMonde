"""A dependency-light CLI for deciding which exact check a source needs."""

import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]
CASE = Path(__file__).resolve().parent


class NeutralSourceTriage(unittest.TestCase):
    def test_isolated_neutral_inspector_routes_without_replay_or_economy(self):
        import runpy
        fixture = runpy.run_path(str(CASE / "test_migrate_pinned_legacy_navigation.py"))["fixture"]
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            cli = folder / "inspect-neutral-legacy-source.py"
            for name in (cli.name, "legacy-source-reader.py"):
                shutil.copyfile(SCRIPTS / name, folder / name)
            source = folder / "archived-world.json"
            sidecar = source.with_suffix(".json.journal")
            cases = (
                ({}, (), False, 0, "exact-v3-neutral-cut-review"),
                ({}, (), True, 2, "frozen-journal-needs-exact-replay-evidence"),
                ({"modName": "PRIVATE_VALUE"}, (), False, 0,
                 "historical-domain-state-refused-for-neutral-projection"),
                ({"PRIVATE_KEY_NAME": {"effect": "PRIVATE_VALUE"}}, (), False, 0,
                 "unrecognized-world-structure-refused-for-neutral-projection"),
                ({}, ("--browser-slot-value",), False, 0, "browser-value-needs-separate-source-review"),
            )
            for changes, flags, journal, status, expected in cases:
                with self.subTest(expected=expected):
                    source.write_text(json.dumps(fixture() | changes), encoding="utf-8")
                    if journal:
                        sidecar.write_bytes(b"not-a-replayable-journal")
                    else:
                        sidecar.unlink(missing_ok=True)
                    before = {path.name: path.read_bytes() for path in folder.iterdir()}
                    inspected = subprocess.run(
                        [sys.executable, "-B", cli, source, "--neutral-next-check", *flags],
                        capture_output=True, check=False, cwd=folder, timeout=15,
                    )
                    self.assertEqual(inspected.returncode, status, inspected.stderr)
                    report = json.loads(inspected.stdout)
                    self.assertEqual(report["next_check"], expected)
                    self.assertNotIn(b"PRIVATE_VALUE", inspected.stdout)
                    self.assertNotIn(b"PRIVATE_KEY_NAME", inspected.stdout)
                    self.assertTrue(report["requires_independent_source_evidence"])
                    self.assertFalse(any(report[key] for key in
                                         ("source_authority_verified", "native_compatibility_verified",
                                          "full_world_import")))
                    self.assertEqual({path.name: path.read_bytes() for path in folder.iterdir()}, before)

    def test_neutral_v3_world_field_boundary_matches_the_pinned_catalog(self):
        import runpy
        reader = runpy.run_path(str(SCRIPTS / "legacy-source-reader.py"))
        fields = set()
        catalog = SCRIPTS.parent / "docs" / "legacy-interface-catalog.tsv"
        for line in catalog.read_text(encoding="utf-8").splitlines()[1:]:
            category, name, *_ = line.split("\t")
            if category in ("world_v3_field", "backend_checkpoint_field"):
                self.assertNotIn(name, fields)
                fields.add(name)
        self.assertEqual(len(fields), 62)
        self.assertEqual(reader["NEUTRAL_V3_WORLD_KEYS"], fields)

    def test_standalone_envelope_preserves_the_legacy_cli_output(self):
        with tempfile.TemporaryDirectory() as work:
            source = Path(work) / "pending.new-11"
            source.write_bytes(b"{}")
            command = [sys.executable, "-B"]
            standalone = subprocess.run(
                [*command, SCRIPTS / "inspect-neutral-legacy-source.py", source],
                capture_output=True, check=False, timeout=15)
            prior = subprocess.run(
                [*command, SCRIPTS / "import-legacy-economy.py", source, "--classify-legacy-source"],
                capture_output=True, check=False, timeout=15)
            self.assertEqual((standalone.returncode, standalone.stdout), (prior.returncode, prior.stdout))
            self.assertEqual(standalone.returncode, 2)
