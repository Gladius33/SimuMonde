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

    def test_pinned_companion_is_not_counted_and_is_not_silently_excluded(self):
        self.series("with-fix", (71, 72, 73))
        fix = self.empty("Mechanical test repair")
        first = self.merge("with-fix")
        with self.assertRaisesRegex(audit.AuditError, "unnumbered companion"):
            audit.audit(self.repo, self.base, 70, first)
        result = audit.audit(self.repo, self.base, 70, first, companions=(f"{first}:{fix}",))
        self.assertEqual(result["integrated_numbered_iterations"], 3)
        self.assertEqual(result["lots"][0]["excluded_companions"], [fix])
        self.assertEqual(result["register_lag"], 3)

    def test_companion_pins_do_not_hide_numbered_work_or_wrong_integrations(self):
        tip = self.series("with-fix", (71, 72, 73))
        fix = self.empty("Mechanical test repair")
        first = self.merge("with-fix")
        for pins in ((f"{self.base}:{fix}",), (f"{first}:{tip}",), ("main:HEAD",),
                     (f"{first}:{fix}", f"{first}:{fix}")):
            with self.subTest(pins=pins), self.assertRaises(audit.AuditError):
                audit.audit(self.repo, self.base, 70, first, companions=pins)
        with self.assertRaisesRegex(audit.AuditError, "pin not used"):
            audit.audit(self.repo, self.base, 70, first,
                        companions=(f"{first}:{fix}", f"{first}:{tip}"))

    def test_scopes_are_declared_ranges_not_subject_or_file_inference(self):
        def integrated(branch, first, message):
            self.series(branch, range(first, first + 3))
            self.git("checkout", "-q", "main")
            self.git("merge", "--no-ff", "-qm", message, branch)
            return self.git("rev-parse", "HEAD")

        integrated("med", 71, "Merge pull request #17 from Project/oscar/p01-71-73-example")
        integrated("core", 74, "Merge pull request #18 from Project/oscar/socle-74-76-example")
        unknown = integrated("unknown", 77, "Integrate UI-ish thing without declared module")
        result = audit.audit(self.repo, self.base, 70, unknown, with_scopes=True)
        scopes = result["numbered_iterations_by_module"]
        self.assertEqual((scopes["p01"], scopes["socle"], scopes["unclassified"]), (3, 3, 3))
        self.assertEqual(scopes["p02"], 0)
        self.assertEqual(sum(scopes.values()), result["integrated_numbered_iterations"])
        self.assertEqual([lot["pull_request"] for lot in result["lots"]], [17, 18, None])
        wrong = integrated("wrong", 80, "Merge pull request #22 from Project/oscar/p01-77-79-example")
        with self.assertRaisesRegex(audit.AuditError, "declared module range"):
            audit.audit(self.repo, self.base, 70, wrong, with_scopes=True)

    def github_merge(self, branch, first, declared_branch, pr):
        self.series(branch, range(first, first + 3))
        self.git("checkout", "-q", "main")
        subject = f"Merge pull request #{pr} from Project/oscar/{declared_branch}"
        self.git("merge", "--no-ff", "-qm", subject, branch)
        return self.git("rev-parse", "HEAD")

    def test_exact_review_pins_separate_verified_and_functional_lots_without_guessing(self):
        first = self.github_merge("one", 71, "iterations-71-73-neutral", 11)
        second = self.github_merge("two", 74, "socle-74-76-review", 12)
        third = self.github_merge("three", 77, "p01-77-79-synthetic", 13)
        old = audit.audit(self.repo, self.base, 70, third, with_scopes=True)
        self.assertEqual(old["numbered_iterations_by_module"]["unclassified"], 3)
        self.assertNotIn("numbered_iterations_by_reviewed_kind", old)
        new = audit.audit(self.repo, self.base, 70, third, reviewed_lots=(
            f"{first}:11:71:73:socle:functional",
            f"{second}:12:74:76:socle:verification",
        ))
        self.assertEqual(new["integrated_numbered_iterations"], 9)
        self.assertEqual(new["numbered_iterations_by_module"]["socle"], 6)
        self.assertEqual(new["numbered_iterations_by_module"]["p01"], 3)
        self.assertEqual(new["numbered_iterations_by_reviewed_kind"], {
            "functional": 3, "verification": 3, "unclassified": 3,
        })
        self.assertEqual([lot["pull_request"] for lot in new["lots"]], [11, 12, 13])
        self.assertEqual([lot["reviewed_kind"] for lot in new["lots"]],
                         ["functional", "verification", "unclassified"])

    def test_review_pins_cannot_change_existing_scope_or_pin_the_wrong_merge(self):
        first = self.github_merge("one", 71, "socle-71-73-reviewed", 11)
        for pin, error in (
            (f"{first}:12:71:73:socle:functional", "exact PR"),
            (f"{first}:11:72:74:socle:functional", "numbered range"),
            (f"{first}:11:71:73:p01:functional", "conflicts"),
            (f"{self.base}:11:71:73:socle:functional", "not used"),
            (f"{first}:11:71:75:socle:functional", "exactly three"),
            (f"{first}:11:71:73:socle:unknown", "invalid reviewed lot"),
        ):
            with self.subTest(pin=pin), self.assertRaisesRegex(audit.AuditError, error):
                audit.audit(self.repo, self.base, 70, first, reviewed_lots=(pin,))
        pin = f"{first}:11:71:73:socle:functional"
        with self.assertRaisesRegex(audit.AuditError, "duplicate"):
            audit.audit(self.repo, self.base, 70, first, reviewed_lots=(pin, pin))

    def test_mismatched_review_pin_keeps_cli_stdout_empty(self):
        head = self.github_merge("lot", 71, "iterations-71-73-case", 11)
        result = subprocess.run(
            (sys.executable, "-B", str(SCRIPT), "--repo", str(self.repo), "--base",
             self.base, "--base-iteration", "70", "--head", head,
             "--reviewed-lot", f"{head}:10:71:73:socle:verification"),
            capture_output=True, check=False,
        )
        self.assertEqual((result.returncode, result.stdout), (1, b""))
        self.assertIn(b"reviewed pin", result.stderr)

    def test_exact_plan_criteria_are_reported_separately_and_malformed_sets_refused(self):
        plan = self.repo / "docs" / "SUIVI_ITERATIONS.tsv"
        plan.parent.mkdir()
        text = ["id\tchantier\tetat\tcritere\tdemonstration"]
        for module, identities in audit.PLAN_MODULES.items():
            for i, identity in enumerate(identities):
                state = ("validee" if i < 2 else "a_faire") if module == "p01" else "en_cours"
                text.append(f"{identity}\t{module}\t{state}\ta criterion\tproof.rs")
        indexed = "\n".join(text) + "\n"
        plan.write_bytes(indexed.encode())
        register = self.repo / "ETAT_ITERATION.json"
        register.write_text('{"iteration":70,"mvp_ready":false,"full_rust_parity":false}', encoding="ascii")
        self.git("add", "docs", "ETAT_ITERATION.json")
        self.git("commit", "-qm", "Write fixed criterion plan")
        head = self.git("rev-parse", "HEAD")
        # A dirty working copy must never be treated as published evidence.
        plan.write_text("invalid", encoding="ascii")
        result = audit.audit(self.repo, self.base, 70, head, with_plan=True)
        proof = result["qualification_plan"]
        self.assertEqual(result["integrated_numbered_iterations"], 0)
        self.assertEqual(proof["criteria_total"]["total"], 89)
        self.assertEqual(proof["criteria_total"]["validee"], 2)
        self.assertEqual(proof["criteria_by_module"]["p01"]["total"], 12)
        self.assertEqual(proof["criteria_by_module"]["socle"]["total"], 28)
        self.assertFalse(proof["static_register_flags"]["mvp_ready"])
        for bad in (indexed.replace("M01-01", "M01-02", 1),
                    "\n".join(text[:-1]) + "\n",
                    indexed.replace("validee", "done", 1),
                    indexed.replace("p01\tvalidee\ta criterion\tproof.rs", "p01\tvalidee\ta criterion\t-", 1)):
            with self.subTest(bad=bad[:100]):
                plan.write_bytes(bad.encode())
                self.git("add", "docs")
                broken = self.git("commit", "-qm", "Malformed plan")
                self.assertEqual(broken, "")
                with self.assertRaises(audit.AuditError):
                    audit.audit(self.repo, self.base, 70, self.git("rev-parse", "HEAD"), with_plan=True)
