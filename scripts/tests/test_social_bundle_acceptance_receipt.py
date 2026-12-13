"""The extracted review verifier must not accept a guessed test count."""
from pathlib import Path
import runpy
import subprocess
import unittest

VERIFY = runpy.run_path(str(Path(__file__).resolve().parents[1] / "verify-native-social-bundle.py"))


class SocialBundleAcceptanceReceipt(unittest.TestCase):
    def setUp(self):
        names = sorted(VERIFY["ARCHIVED_TESTS"])
        self.lines = [f"{n} (test_migrate_pinned_legacy_social.ExactSocialCut.{n}) ... ok"
                      for n in names]
        self.summary = f"\n\nRan {len(names)} tests in 1.0s\n\nOK\n"

    def record(self, lines, *, summary=None, code=0, stdout=""):
        if summary is None:
            summary = self.summary
        return subprocess.CompletedProcess([], code, stdout, "\n".join(lines) + summary)

    def test_exact_named_passes_are_required(self):
        validator = VERIFY["validate_archived_suite"]
        validator(self.record(self.lines))
        wrong = [
            self.record(self.lines[:-1]),
            self.record(self.lines[:-1] + [self.lines[0]]),
            self.record([line.replace("ExactSocialCut", "Other") for line in self.lines]),
            self.record([self.lines[0].replace(" ... ok", " ... skipped 'no archive'")] + self.lines[1:]),
            self.record(self.lines, summary=self.summary.replace(f"Ran {len(self.lines)}", f"Ran {len(self.lines) - 1}")),
            self.record(self.lines, code=1),
            self.record(self.lines, stdout="unexpected result"),
        ]
        for result in wrong:
            with self.subTest(result=result), self.assertRaises(ValueError):
                validator(result)
