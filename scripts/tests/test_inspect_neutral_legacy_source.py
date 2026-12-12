"""A dependency-light CLI for deciding which exact check a source needs."""

import hashlib
import json
import os
import runpy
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

    def test_both_neutral_projections_refuse_a_repinned_unknown_v3_field(self):
        fixture = runpy.run_path(str(CASE / "test_migrate_pinned_legacy_navigation.py"))["fixture"]
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source = folder / "world.json"
            doc = fixture()
            archive = os.environ.get("SIMUMONDE_REFERENCE_ZIP")
            if archive:
                support = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))
                path = Path(archive).resolve()
                self.assertEqual(hashlib.sha256(path.read_bytes()).hexdigest(),
                                 "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
                extracted = support["extract_reference"](path, folder)
                node = shutil.which("node")
                self.assertIsNotNone(node)
                produced = subprocess.run(
                    [node, "--input-type=module", "-e",
                     "import {World} from './src/core.mjs';"
                     "const w=new World(4,79); w.step();"
                     "process.stdout.write(JSON.stringify(w.serialize()));"],
                    cwd=extracted, capture_output=True, check=True, timeout=15)
                doc = json.loads(produced.stdout)

            def call(script, pin_flag, sha, *args):
                return subprocess.run(
                    [sys.executable, "-B", SCRIPTS / script, source, pin_flag, sha, *args],
                    capture_output=True, check=False, cwd=folder, timeout=20)

            cases = (
                ("migrate-pinned-legacy-navigation.py", "--source-sha256",
                 ("--known-layout", "v0.4.126-base")),
                ("export-legacy-neutral-admission.py", "--require-base-sha256",
                 ("--known-layout", "v0.4.126-base", "--place", "market")),
                ("export-legacy-neutral-admission.py", "--require-base-sha256",
                 ("--known-layout", "v0.4.126-base-full", "--map-place", "market",
                  "--map-place", "clinic", "--map-place", "farm", "--map-place", "homes",
                  "--map-place", "depot")),
            )
            clean = json.dumps(doc).encode()
            source.write_bytes(clean)
            for script, flag, args in cases:
                accepted = call(script, flag, hashlib.sha256(clean).hexdigest(), *args)
                self.assertEqual((accepted.returncode, accepted.stderr), (0, b""))
                self.assertTrue(accepted.stdout)

            modified = json.dumps(doc | {"PRIVATE_FIELD": {"effect": "PRIVATE_VALUE"}}).encode()
            source.write_bytes(modified)
            before = {path.name for path in folder.iterdir()}
            saved = source.stat().st_mtime_ns
            for script, flag, args in cases:
                refused = call(script, flag, hashlib.sha256(modified).hexdigest(), *args)
                self.assertEqual((refused.returncode, refused.stdout), (2, b""))
                self.assertNotIn(b"PRIVATE_FIELD", refused.stderr)
                self.assertNotIn(b"PRIVATE_VALUE", refused.stderr)
            self.assertEqual((source.read_bytes(), source.stat().st_mtime_ns), (modified, saved))
            self.assertEqual({path.name for path in folder.iterdir()}, before)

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
