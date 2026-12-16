"""Integration checks with real Git trees, not a mutable checkout."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


SCRIPT = Path(__file__).resolve().parents[1] / "audit-reference-inventory.py"
PATH = "fixtures/reference-test-inventory-v0.4.126.tsv"
WITNESS = "crates/foundation/tests/proof.rs"


class HistoricalReferenceAudit(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.repo = Path(work.name)
        self.git("init", "--quiet")
        self.git("config", "user.name", "Inventory test")
        self.git("config", "user.email", "inventory-test@example.invalid")
        self.git("config", "core.autocrlf", "false")
        self.write(WITNESS, "#[test]\nfn exact_reference() {}\n")
        self.write("docs/proof.md", "# An explanatory note\n")
        self.write("scripts/tests/test_legacy.py",
                   "import unittest\nclass TestLegacy(unittest.TestCase):\n"
                   "    def test_exact(self):\n        pass\n")
        self.inventory(first=("partial", WITNESS + "#exact_reference"))
        self.base = self.commit()

    def git(self, *args):
        return subprocess.check_output(
            ("git", "-C", str(self.repo), *args), text=True, encoding="utf-8"
        ).strip()

    def write(self, name, content):
        path = self.repo / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content, encoding="utf-8", newline="\n")

    def inventory(self, first=("unassessed", "-"), second=("unassessed", "-"), *, last=320):
        pairs = [first, second]
        lines = ["id\tstatus\tevidence\ttitle"]
        for i in range(1, last + 1):
            status, refs = pairs[i - 1] if i <= len(pairs) else ("unassessed", "-")
            lines.append(f"{i}\t{status}\t{refs}\tArchived case {i}")
        self.write(PATH, "\n".join(lines) + "\n")

    def commit(self):
        self.git("add", "--all")
        self.git("commit", "--quiet", "-m", "Record inventory fixture")
        return self.git("rev-parse", "HEAD")

    def audit(self, revision, *args):
        return subprocess.run(
            (sys.executable, "-B", str(SCRIPT), "--repo", str(self.repo),
             "--revision", revision, *args), capture_output=True, check=False,
        )

    def assert_refused(self, result, marker):
        self.assertEqual((result.returncode, result.stdout), (2, b""))
        self.assertIn(marker, result.stderr)

    def test_actual_commits_show_promotions_without_counting_a_dirty_checkout(self):
        self.inventory(first=("verified", WITNESS + "#exact_reference;docs/proof.md"),
                       second=("verified", "scripts/tests/test_legacy.py#test_exact"))
        tip = self.commit()
        self.inventory(first=("verified", WITNESS + "#not_a_symbol"), last=319)
        self.write(WITNESS, "not a Rust test")
        result = self.audit(tip, "--baseline", self.base)
        self.assertEqual((result.returncode, result.stderr), (0, b""))
        data = json.loads(result.stdout)
        self.assertEqual(data["counts"], {"verified": 2, "partial": 0, "unassessed": 318})
        self.assertEqual(data["changed_status"], [
            {"case": 1, "from": "partial", "to": "verified"},
            {"case": 2, "from": "unassessed", "to": "verified"},
        ])
        self.assertEqual(data["revision"], tip)
        self.assertTrue(data["proof_locations_checked"])
        self.assertFalse(data["tests_executed"])
        self.assertFalse(data["criteria_qualified"])

    def test_rejects_symbol_only_notes_or_plain_functions(self):
        self.inventory(first=("verified", "docs/proof.md"))
        self.assert_refused(self.audit(self.commit()), b"lacks a runnable proof reference")
        self.inventory(first=("verified", WITNESS + "#exact_reference"))
        self.write(WITNESS, "fn exact_reference() {}\n")
        self.assert_refused(self.audit(self.commit()), b"invalid committed proof reference")

    def test_rejects_aliases_and_parent_paths_without_reading_working_tree(self):
        self.inventory(first=("verified", "crates/../" + WITNESS + "#exact_reference"))
        self.assert_refused(self.audit(self.commit()), b"invalid committed proof reference")
        self.inventory(first=("verified", WITNESS + "#exact_reference"))
        self.git("add", "--all")
        oid = self.git("hash-object", "-w", WITNESS)
        self.git("update-index", "--cacheinfo", f"120000,{oid},{WITNESS}")
        self.git("commit", "--quiet", "-m", "Write link-mode proof")
        self.assert_refused(self.audit(self.git("rev-parse", "HEAD")), b"not a regular committed file")

    def test_rejects_missing_case_and_symbolic_revision(self):
        self.assert_refused(self.audit("HEAD"), b"exact commit ID")
        self.inventory(last=319)
        self.assert_refused(self.audit(self.commit()), b"invalid inventory shape")

    def test_partial_status_is_not_promoted_by_a_working_url_or_named_test(self):
        data = json.loads(self.audit(self.base).stdout)
        self.assertEqual(data["counts"], {"verified": 0, "partial": 1, "unassessed": 319})
        self.assertFalse(data["criteria_qualified"])


if __name__ == "__main__":
    unittest.main()
