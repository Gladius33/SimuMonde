"""Candidate archive checks use deliberate non-executable fixtures."""
import sys
import tempfile
import unittest
from pathlib import Path
import runpy

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
import p01_candidate_artifact_bytes as audit
from test_p01_standalone_sbom import REV, TARGET, PROGRAM, fixture, sha


class CandidateArtifactBytes(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        raw, outer, inner = fixture()
        self.kit = self.root / "kit.zip"
        self.kit.write_bytes(raw)
        self.entry = {"target": TARGET, "kit_sha256": sha(raw), "runtime_sha256": sha(outer["runtime.tar"]),
                      "binary_sha256": sha(inner[PROGRAM])}
        self.matrix = self.root / "matrix.json"
        targets = [dict(self.entry, target=k) for k in audit.TARGETS]
        self.matrix.write_bytes(audit.MATRIX["canonical"]({"schema": audit.MATRIX["CANDIDATE_SCHEMA"],
             "revision": REV, "scope": audit.MATRIX["SCOPE"], "publication_status": audit.MATRIX["PUBLICATION"],
             "targets": targets}))
        self.pin = sha(self.matrix.read_bytes())

    def test_candidate_pin_checks_exact_bytes_before_opening_any_kit(self):
        self.assertEqual(len(audit.check_matrix(self.matrix, self.pin, REV)["targets"]), 3)
        self.matrix.write_bytes(self.matrix.read_bytes() + b"\n")
        with self.assertRaisesRegex(ValueError, "matrix SHA-256 mismatch"):
            audit.check_matrix(self.matrix, self.pin, REV)

    def test_candidate_entry_checks_real_inner_and_binary_digests_without_execution(self):
        good = audit.verify_entry(self.kit, self.entry, REV)
        self.assertGreater(good["binary_size"], 0)
        self.assertEqual(good["binary_sha256"], self.entry["binary_sha256"])
        for field in ("runtime_sha256", "binary_sha256"):
            with self.assertRaisesRegex(ValueError, "disagrees with candidate evidence"):
                audit.verify_entry(self.kit, self.entry | {field: "3" * 64}, REV)
        with self.assertRaisesRegex(ValueError, "kit SHA-256 mismatch"):
            audit.verify_entry(self.kit, self.entry | {"kit_sha256": "3" * 64}, REV)

    def test_candidate_cli_requires_explicit_partial_scope_and_avoids_partial_stdout(self):
        import json
        import subprocess
        cli = [sys.executable, "-B", str(SCRIPTS / "verify-p01-candidate-artifacts.py"),
               str(self.matrix), "--expect-matrix-sha256", self.pin, "--expect-revision", REV,
               "--kit", f"{TARGET}={self.kit}"]
        def run(*options):
            return subprocess.run(cli + list(options), check=False, capture_output=True, timeout=15)

        refused = run()
        self.assertEqual((refused.returncode, refused.stdout), (2, b""))
        self.assertIn(b"all three exact target kits", refused.stderr)
        allowed = run("--allow-partial")
        self.assertEqual(allowed.returncode, 0, allowed.stderr)
        report = json.loads(allowed.stdout)
        self.assertFalse(report["all_artifact_bytes_verified"])
        self.assertFalse(report["did_execute_packaged_content"])
        self.assertFalse(report["clinical_validation"])
        self.assertEqual(report["missing_targets"], [x for x in audit.TARGETS if x != TARGET])
        self.assertEqual([x["target"] for x in report["verified_targets"]], [TARGET])
        self.assertEqual(report["publication_status"], audit.MATRIX["PUBLICATION"])
        for args in (("--kit", f"{TARGET}={self.kit}"),
                     ("--kit", "unknown=missing"),
                     ("--kit", f"x86_64-unknown-linux-gnu={self.kit}")):
            refused = run("--allow-partial", *args)
            self.assertEqual((refused.returncode, refused.stdout), (2, b""))

    def test_candidate_all_targets_reject_split_installers_and_require_exact_installer_pin(self):
        def set_all(*, split=False):
            specs, entries = [], []
            for i, t in enumerate(audit.TARGETS):
                install = b"raise RuntimeError('different installer')\n" if split and not i else installer
                raw, outer, inner = fixture(target=t, installer=install)
                path = self.root / f"{t}.zip"
                path.write_bytes(raw)
                program = "simumonde-medical.exe" if t.endswith("-windows-msvc") else "simumonde-medical"
                entries.append({"target": t, "kit_sha256": sha(raw), "runtime_sha256": sha(outer["runtime.tar"]),
                                "binary_sha256": sha(inner[program])})
                specs.append(f"{t}={path}")
            doc = audit.check_matrix(self.matrix, self.pin, REV)
            raw = audit.MATRIX["canonical"](doc | {"targets": entries})
            path = self.root / "all-targets.json"
            path.write_bytes(raw)
            return path, sha(raw), REV, specs

        installer = b"raise AssertionError('no execution')\n"
        args = set_all()
        result = audit.verify_candidate(*args, expected_installer=sha(installer))
        self.assertTrue(result["all_artifact_bytes_verified"])
        self.assertTrue(result["same_installer_in_all_three_kits"])
        self.assertTrue(result["installer_independently_pinned"])
        self.assertEqual([x["target"] for x in result["verified_targets"]], list(audit.TARGETS))
        with self.assertRaisesRegex(ValueError, "independently pinned installer"):
            audit.verify_candidate(*args, expected_installer="1" * 64)
        with self.assertRaisesRegex(ValueError, "different installers"):
            audit.verify_candidate(*set_all(split=True))
