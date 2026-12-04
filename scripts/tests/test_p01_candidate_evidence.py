"""Matrix contract tests with fictitious receipts; never a release record."""

import copy
import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


TOOLS = Path(__file__).resolve().parents[1]
REVISION = "1" * 40


def module(path):
    spec = importlib.util.spec_from_file_location(path.stem, path)
    result = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(result)
    return result


MATRIX = module(TOOLS / "assemble-p01-candidate-evidence.py")
PROOF = module(TOOLS / "validate-p01-platform-evidence.py")


def report(target):
    scope = "fictional-runtime-qualification"
    receipt = {
        "schema": "simumonde-p01-recipient-receipt-v1", "revision": REVISION, "target": target,
        "kit_sha256": "a" * 64, "runtime_sha256": "b" * 64, "binary_sha256": "c" * 64,
        "calculated_signed_nmol": [0, 4, -4], "exact_restart_suffix_steps": [1, 2],
        "scope": scope, "accepted": True, "installed": True,
    }
    return {
        "schema": "simumonde-p01-installed-acceptance-v1", "revision": REVISION, "target": target,
        "scope": scope, "archive_sha256": "b" * 64, "binary_sha256": "c" * 64,
        "directional_inert_advection_row": "fixed synthetic fixture", "recipient_kit_receipt": receipt,
    }


class CandidateEvidence(unittest.TestCase):
    def setUp(self):
        path = tempfile.TemporaryDirectory()
        self.addCleanup(path.cleanup)
        self.root = Path(path.name)
        self.platforms = []
        for i, t in enumerate(MATRIX.TARGETS):
            native = self.root / f"native-{i}.json"
            native.write_bytes(json.dumps(report(t)).encode("ascii"))
            path = self.root / f"evidence-{i}.json"
            path.write_bytes(subprocess.check_output([
                sys.executable, TOOLS / "validate-p01-platform-evidence.py", native,
                "--expect-revision", REVISION, "--expect-target", t,
            ], timeout=15))
            self.platforms.append(path)

    def test_platform_output_canonical_and_sorted_matrix_independent_of_input_order(self):
        for i, path in enumerate(self.platforms):
            self.assertEqual(MATRIX.decode_record(path.read_bytes())["target"], MATRIX.TARGETS[i])
        assembled = MATRIX.assemble(self.platforms, REVISION)
        self.assertEqual(MATRIX.assemble(list(reversed(self.platforms)), REVISION), assembled)
        data = MATRIX.canonical(assembled)
        self.assertEqual(MATRIX.validate_matrix(data, REVISION), assembled)
        self.assertEqual(assembled["publication_status"], "not-authorized-by-this-record")

    def test_mixed_and_duplicate_targets_are_rejected(self):
        with self.assertRaisesRegex(ValueError, "duplicate target"):
            MATRIX.assemble([self.platforms[0]] * 3, REVISION)
        path = self.platforms[2]
        value = MATRIX.decode_record(path.read_bytes())
        value["revision"] = "2" * 40
        path.write_bytes(MATRIX.canonical(value))
        with self.assertRaisesRegex(ValueError, "revision mismatch"):
            MATRIX.assemble(self.platforms, REVISION)

    def test_forged_approval_or_noncanonical_matrix_rejected(self):
        assembled = MATRIX.assemble(self.platforms, REVISION)
        with self.assertRaisesRegex(ValueError, "noncanonical JSON"):
            MATRIX.validate_matrix(b" " + MATRIX.canonical(assembled), REVISION)
        value = copy.deepcopy(assembled)
        value["publication_status"] = "approved"
        with self.assertRaisesRegex(ValueError, "publication status"):
            MATRIX.validate_matrix(MATRIX.canonical(value), REVISION)
        assembled["targets"].reverse()
        with self.assertRaisesRegex(ValueError, "unsorted"):
            MATRIX.validate_matrix(MATRIX.canonical(assembled), REVISION)

    def test_runtime_digest_and_literal_check_types_bound(self):
        target = MATRIX.TARGETS[0]
        wrong = report(target)
        wrong["recipient_kit_receipt"]["binary_sha256"] = "9" * 64
        with self.assertRaisesRegex(ValueError, "digest does not match"):
            PROOF.validate(json.dumps(wrong).encode("ascii"), REVISION, target)
        wrong = report(target)
        wrong["recipient_kit_receipt"]["exact_restart_suffix_steps"] = [True, 2]
        with self.assertRaisesRegex(ValueError, "restart"):
            PROOF.validate(json.dumps(wrong).encode("ascii"), REVISION, target)


if __name__ == "__main__":
    unittest.main()
