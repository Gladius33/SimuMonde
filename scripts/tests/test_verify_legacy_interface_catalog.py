"""Entrypoint checks; genuine archive smoke is opt-in because it is private."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "scripts" / "verify-legacy-interface-catalog.py"
CATALOG = ROOT / "docs" / "legacy-interface-catalog.tsv"
CONTRACTS = CATALOG.with_name("legacy-http-contracts.tsv")
FORMATS = CATALOG.with_name("legacy-format-shapes.tsv")
DECISIONS = CATALOG.with_name("legacy-format-decisions.tsv")
NESTED = CATALOG.with_name("legacy-nested-format-shapes.tsv")
HEADER = "category\tname\tdisposition\tdecision\n"


def audit(archive, *options):
    return subprocess.run(
        [sys.executable, str(SCRIPT), str(archive), *map(str, options)],
        capture_output=True, text=True, timeout=30, check=False,
    )


class HistoricalInterfaceCatalog(unittest.TestCase):
    def test_bad_hash_is_refused_before_node_or_zip_decoding(self):
        with tempfile.TemporaryDirectory() as directory:
            archive = Path(directory, "untrusted.zip")
            archive.write_bytes(b"not the accepted archive")
            result = audit(archive, "--node", Path(directory, "missing-node"))
            self.assertEqual(result.returncode, 2)
            self.assertIn("does not match pinned", result.stderr)
            self.assertEqual(result.stdout, "")

    def test_duplicate_and_invalid_dispositions_fail_closed(self):
        row = "command\tpause\tdifferent\tNative pause is explicit state.\n"
        for text, expected in ((HEADER + row * 2, "duplicate catalog"),
                               (HEADER + row.replace("different", "same"), "invalid decision")):
            with self.subTest(expected=expected), tempfile.TemporaryDirectory() as directory:
                bad_catalog = Path(directory, "broken.tsv")
                bad_catalog.write_text(text, encoding="utf-8")
                result = audit("not-opened.zip", "--catalog", bad_catalog)
                self.assertEqual(result.returncode, 2)
                self.assertIn(expected, result.stderr)
                self.assertEqual(result.stdout, "")

    def test_bad_contract_matrix_refuses_to_launch_archive(self):
        text = CONTRACTS.read_text(encoding="utf-8")
        header, row, *_ = text.splitlines()
        for content, diagnostic in (
            (header + "\n" + row + "\n" + row + "\n", "invalid legacy HTTP contract row"),
            ("x" * 65_537, "matrix exceeds its read bound"),
        ):
            with self.subTest(diagnostic=diagnostic), tempfile.TemporaryDirectory() as directory:
                bad_matrix = Path(directory, "bad.tsv")
                bad_matrix.write_text(content, encoding="utf-8")
                result = audit("not-opened.zip", "--contracts", bad_matrix)
                self.assertEqual(result.returncode, 2)
                self.assertIn(diagnostic, result.stderr)
                self.assertEqual(result.stdout, "")

    def test_bad_format_matrix_refuses_before_launching_archive(self):
        for row in ("journal-entry\tseq:integer", "journal-entry\tseq:number,seq:number",
                    "world-v3-column-widths\trouteNodes:number"):
            with self.subTest(row=row), tempfile.TemporaryDirectory() as directory:
                bad = Path(directory, "bad.tsv")
                bad.write_text("profile\tmembers\n" + row + "\n", encoding="ascii")
                result = audit("not-opened.zip", "--formats", bad)
                self.assertEqual((result.returncode, result.stdout), (2, ""))
                self.assertIn("invalid legacy format row", result.stderr)

    def test_bad_format_decisions_refuse_before_launching_archive(self):
        header, row, *_ = DECISIONS.read_text(encoding="ascii").splitlines()
        for bad_rows in (
            [row, row],
            [row.replace("archived-observation-only", "approved")],
            [row.replace("\tnone\t", "\tpinned-lineage\t")],
            [row.replace("Archived recovery", "X" * 250)],
        ):
            with self.subTest(bad_rows=bad_rows), tempfile.TemporaryDirectory() as directory:
                decisions = Path(directory, "bad.tsv")
                decisions.write_text("\n".join([header, *bad_rows, ""]), encoding="ascii")
                result = audit("not-opened.zip", "--format-decisions", decisions)
                self.assertEqual((result.returncode, result.stdout), (2, ""))
                self.assertIn("invalid legacy format decision row", result.stderr)

    def test_bad_nested_matrix_refuses_to_launch_archive(self):
        header, row, *_ = NESTED.read_text(encoding="ascii").splitlines()
        for rows in ([row, row], [row.replace("navigation-decode-known-edge", "typed-venue-capacity")],
                     [row.replace("[number]", "[SomeValue]")]):
            with self.subTest(rows=rows), tempfile.TemporaryDirectory() as directory:
                bad = Path(directory, "bad.tsv")
                bad.write_text("\n".join([header, *rows, ""]), encoding="ascii")
                result = audit("not-opened.zip", "--nested-formats", bad)
                self.assertEqual((result.returncode, result.stdout), (2, ""))
                self.assertIn("invalid legacy nested format row", result.stderr)

    @unittest.skipUnless(os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "private reference not supplied")
    def test_populated_nested_shapes_refuse_wrong_width_or_missing_profile(self):
        archive = Path(os.environ["SIMUMONDE_REFERENCE_ZIP"])
        lines = NESTED.read_text(encoding="ascii").splitlines()
        self.assertIn("queued-v3\tadmissionWaiting\t", lines[3])
        for rows in (
            lines[:3] + lines[4:],
            lines[:3] + [lines[3].replace("[number,number,number]", "[number,number]")] + lines[4:],
        ):
            with self.subTest(rows=rows), tempfile.TemporaryDirectory() as directory:
                bad = Path(directory, "bad.tsv")
                bad.write_text("\n".join([*rows, ""]), encoding="ascii")
                result = audit(archive, "--nested-formats", bad)
                self.assertEqual((result.returncode, result.stdout), (2, ""))
                self.assertEqual(json.loads(result.stderr), {
                    "nested_format_drift": [["queued-v3", "admissionWaiting"]],
                })

    @unittest.skipUnless(os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "private reference not supplied")
    def test_live_archive_requires_one_decision_per_observed_shape(self):
        archive = Path(os.environ["SIMUMONDE_REFERENCE_ZIP"])
        lines = DECISIONS.read_text(encoding="ascii").splitlines()
        self.assertIn("archived-compaction-copy-recovery\t", lines[1])
        extra = lines[1].replace("archived-compaction-copy-recovery", "unseen-format", 1)
        with tempfile.TemporaryDirectory() as directory:
            altered = Path(directory, "altered.tsv")
            altered.write_text("\n".join([lines[0], *lines[2:], extra, ""]), encoding="ascii")
            rejected = audit(archive, "--format-decisions", altered)
        self.assertEqual((rejected.returncode, rejected.stdout), (2, ""))
        self.assertEqual(json.loads(rejected.stderr), {
            "missing_format_decisions": ["archived-compaction-copy-recovery"],
            "unobserved_format_decisions": ["unseen-format"],
        })

    @unittest.skipUnless(os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "private reference not supplied")
    def test_capacity_reset_requires_explicit_null_in_evidence(self):
        archive = Path(os.environ["SIMUMONDE_REFERENCE_ZIP"])
        original = CONTRACTS.read_text(encoding="utf-8")
        self.assertEqual(original.count("positive-override|null-resets"), 1)
        with tempfile.TemporaryDirectory() as directory:
            altered = Path(directory, "altered.tsv")
            altered.write_text(original.replace("null-resets", "omission-resets"), encoding="utf-8")
            result = audit(archive, "--contracts", altered)
        self.assertEqual((result.returncode, result.stdout), (2, ""))
        self.assertEqual(json.loads(result.stderr), {"contract_drift": [["command", "buildingCapacity"]]})

    @unittest.skipUnless(os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "private reference not supplied")
    def test_silent_legacy_noops_must_not_be_documented_as_applied(self):
        archive = Path(os.environ["SIMUMONDE_REFERENCE_ZIP"])
        lines = CONTRACTS.read_text(encoding="utf-8").splitlines()
        controls = {"player", "weather"}
        changed = set()
        for index, line in enumerate(lines):
            category, name, *_ = line.split("\t")
            if category == "command" and name in controls:
                self.assertIn("invalid-noop-200", line)
                lines[index] = line.replace("invalid-noop-200", "accepted-and-applied")
                changed.add(name)
        self.assertEqual(changed, controls)
        with tempfile.TemporaryDirectory() as directory:
            altered = Path(directory, "altered.tsv")
            altered.write_text("\n".join([*lines, ""]), encoding="utf-8")
            result = audit(archive, "--contracts", altered)
        self.assertEqual((result.returncode, result.stdout), (2, ""))
        self.assertEqual(json.loads(result.stderr), {
            "contract_drift": [["command", name] for name in sorted(controls)],
        })

    @unittest.skipUnless(os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "private reference not supplied")
    def test_real_archived_backend_and_catalog_drift(self):
        archive = Path(os.environ["SIMUMONDE_REFERENCE_ZIP"])
        result = audit(archive)
        self.assertEqual(result.returncode, 0, result.stderr)
        report = json.loads(result.stdout)
        self.assertEqual(report["status"], "catalog_matches")
        self.assertEqual(report["nested_format_checks"], 7)
        self.assertFalse(report["rust_behavior_verified"])
        self.assertFalse(report["v1_scope_approved"])
        self.assertEqual(report["format_decisions"], {
            "archived-observation-only": 3, "conditional-source": 5,
            "paired-evidence": 7, "shape-only": 3,
        })
        self.assertEqual(report["counts"], {
            "backend_checkpoint_field": 1, "command": 22, "durable_command": 9,
            "http": 17, "journal_delta_field": 2, "journal_entry_field": 4,
            "world_v3_column": 25, "world_v3_field": 61,
        })
        self.assertEqual(report["contracts"], {"http": 17, "commands": 22, "live_commands": 6})
        self.assertEqual(result.stderr, "")
        live = audit(archive, "--observe-format-shapes")
        self.assertEqual(live.returncode, 0, live.stderr)
        observed = json.loads(live.stdout)
        self.assertIn(["queued-v3", "admissionWaiting",
                       "[[string,[[number,number],[number,number,number]]]]",
                       "typed-venue-first-and-last"], observed["observed_nested_format_shapes"])
        for name, field, shape in (
            ("journal-sparse-array-representation", "changes", "[number,number]"),
            ("journal-full-array-representation", "full", "[number,number,number,number]"),
        ):
            self.assertIn([name, field, shape, "paired-journal-not-standalone"],
                          observed["observed_nested_format_shapes"])
        shapes = observed["observed_format_shapes"]
        self.assertIn("routeNodes:number-x12", shapes["world-v3-column-widths"])
        self.assertNotIn("commandReceipts:", shapes["world-v3-bare"])
        self.assertIn("commandReceipts:", shapes["backend-v3-checkpoint"])
        self.assertIn("paused:boolean", shapes["journal-pause-fields"])
        self.assertIn("lastUpdate:number-x1", shapes["reader-v2-column-widths"])
        self.assertNotIn("lastUpdate:", shapes["reader-v1-column-widths"])
        self.assertNotIn("routeNodes:", shapes["reader-v2-column-widths"])
        self.assertEqual(shapes["journal-sparse-array-representation"], "changes:array")
        self.assertEqual(shapes["journal-full-array-representation"], "full:array")
        phases = ("before-checkpoint", "after-checkpoint", "after-journal-clear")
        for phase in phases:
            self.assertEqual(shapes["compaction-intent-" + phase], "journal:string,next:string,previous:string")
        self.assertEqual(shapes["archived-compaction-copy-recovery"],
                         "originalsUnchanged:boolean,threeCopyStatesEqual:boolean,wrongJournalRefused:boolean")
        self.assertEqual(shapes["archived-neutral-control-reopen"],
                         "exactCopiedState:boolean,noWriteBeforeSave:boolean,originalsUnchanged:boolean")
        with tempfile.TemporaryDirectory() as directory:
            altered = Path(directory, "altered.tsv")
            altered.write_text(FORMATS.read_text(encoding="ascii").replace(
                "routeNodes:number-x12", "routeNodes:number-x11", 1), encoding="ascii")
            rejected = audit(archive, "--formats", altered)
        self.assertEqual((rejected.returncode, rejected.stdout), (2, ""))
        self.assertEqual(json.loads(rejected.stderr), {"format_drift": ["world-v3-column-widths"]})
        with tempfile.TemporaryDirectory() as directory:
            altered = Path(directory, "altered.tsv")
            altered.write_text(FORMATS.read_text(encoding="ascii").replace(
                "journal-full-array-representation\tfull:array",
                "journal-full-array-representation\tchanges:array", 1), encoding="ascii")
            rejected = audit(archive, "--formats", altered)
        self.assertEqual((rejected.returncode, rejected.stdout), (2, ""))
        self.assertEqual(json.loads(rejected.stderr), {"format_drift": ["journal-full-array-representation"]})
        with tempfile.TemporaryDirectory() as directory:
            altered = Path(directory, "altered.tsv")
            table = FORMATS.read_text(encoding="ascii")
            altered.write_text("\n".join(line for line in table.splitlines()
                               if not line.startswith("compaction-intent-after-journal-clear\t")) + "\n",
                               encoding="ascii")
            rejected = audit(archive, "--formats", altered)
        self.assertEqual((rejected.returncode, rejected.stdout), (2, ""))
        self.assertEqual(json.loads(rejected.stderr), {"format_drift": ["compaction-intent-after-journal-clear"]})


        with tempfile.TemporaryDirectory() as directory:
            alternate = Path(directory, "alternate.tsv")
            alternate.write_text(
                CATALOG.read_text(encoding="utf-8").replace(
                    "command\tpause\t", "command\tunknownPause\t", 1
                ),
                encoding="utf-8",
            )
            rejected = audit(archive, "--catalog", alternate)
        self.assertEqual(rejected.returncode, 2)
        self.assertEqual(rejected.stdout, "")
        self.assertEqual(json.loads(rejected.stderr), {
            "missing_decisions": [["command", "pause"]],
            "unobserved_decisions": [["command", "unknownPause"]],
        })

        with tempfile.TemporaryDirectory() as directory:
            altered = Path(directory, "altered.tsv")
            text = CONTRACTS.read_text(encoding="utf-8")
            text = text.replace("unsupported\tcapital,type", "unsupported\ttype", 1)
            text = text.replace("buildings:array", "buildings:object", 1)
            altered.write_text(text, encoding="utf-8")
            rejected = audit(archive, "--contracts", altered)
        self.assertEqual(rejected.returncode, 2)
        self.assertEqual(rejected.stdout, "")
        self.assertEqual(json.loads(rejected.stderr), {
            "contract_drift": [["command", "activateEastMarket"], ["http", "GET /api/v1/admissions"]],
        })


if __name__ == "__main__":
    unittest.main()
