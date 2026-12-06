"""Integration tests exercise actual first-parent Git history."""
import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


SCRIPT = Path(__file__).resolve().parents[1] / "audit-merged-iterations.py"
SPEC = importlib.util.spec_from_file_location("iteration_audit", SCRIPT)
audit = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(audit)


class MergedIterationAudit(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.repo = Path(work.name)
        self.git("init", "--quiet", "-b", "main")
        self.git("config", "user.name", "Integration testing")
        self.git("config", "user.email", "test@example.invalid")
        self.register(70)
        self.base = self.git("rev-parse", "HEAD")

    def git(self, *args):
        return subprocess.check_output(
            ("git", "-C", str(self.repo), *args), text=True, encoding="utf-8"
        ).strip()

    def register(self, iteration):
        (self.repo / "ETAT_ITERATION.json").write_text(
            json.dumps({"iteration": iteration}), encoding="ascii"
        )
        self.git("add", "ETAT_ITERATION.json")
        self.git("commit", "-qm", "Write static register")

    def empty(self, message):
        self.git("commit", "--allow-empty", "-qm", message)
        return self.git("rev-parse", "HEAD")

    def series(self, name, numbers):
        self.git("checkout", "-qb", name)
        for number in numbers:
            self.empty(f"Iteration {number}: example")
        return self.git("rev-parse", "HEAD")

    def merge(self, name):
        self.git("checkout", "-q", "main")
        self.git("merge", "--no-ff", "-qm", f"Integrate {name}", name)
        return self.git("rev-parse", "HEAD")

    def test_exact_merge_excludes_equal_length_staged_series_and_stale_registry(self):
        tip = self.series("first", (71, 72, 73))
        first = self.merge("first")
        self.series("second", (74, 75, 76))
        second = self.merge("second")
        self.series("staged", (77, 78, 79))
        result = audit.audit(self.repo, self.base, 70, second)
        self.assertEqual(result["integrated_iteration"], 76)
        self.assertEqual(result["register_lag"], 6)
        self.assertEqual(result["lots"], [
            {"integration": first, "first": 71, "last": 73},
            {"integration": second, "first": 74, "last": 76},
        ])
        with self.assertRaisesRegex(audit.AuditError, "baseline is not"):
            audit.audit(self.repo, tip, 73, first)

    def test_uncounted_maintenance_update_reconciles_without_adding_iterations(self):
        self.series("numbered", (71, 72, 73))
        self.merge("numbered")
        self.git("checkout", "-qb", "register")
        self.register(73)
        result = audit.audit(self.repo, self.base, 70, self.merge("register"))
        self.assertEqual((result["integrated_numbered_iterations"], result["register_lag"]), (3, 0))

    def test_invalid_numbered_work_is_rejected_without_stdout(self):
        self.series("duplicate", (71, 71, 73))
        head = self.merge("duplicate")
        result = subprocess.run(
            (sys.executable, "-B", str(SCRIPT), "--repo", str(self.repo), "--base",
             self.base, "--base-iteration", "70", "--head", head),
            capture_output=True, check=False,
        )
        self.assertEqual((result.returncode, result.stdout), (1, b""))
        self.assertIn(b"gap, duplicate or unnumbered", result.stderr)

    def test_rejects_registry_ahead_and_spurious_branch_head(self):
        self.series("numbered", (71, 72, 73))
        with self.assertRaisesRegex(audit.AuditError, "two-parent integration"):
            audit.audit(self.repo, self.base, 70, self.git("rev-parse", "HEAD"))
        self.merge("numbered")
        self.register(76)
        with self.assertRaisesRegex(audit.AuditError, "ahead"):
            audit.audit(self.repo, self.base, 70, self.git("rev-parse", "HEAD"))
        with self.assertRaisesRegex(audit.AuditError, "exact commit ID"):
            audit.audit(self.repo, self.base, 70, "main")
