"""Actual offline build/rebuild/publication acceptance for one pinned checkout."""
import hashlib
import json
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]
REPO = SCRIPTS.parent


@unittest.skipUnless(sys.platform == "linux", "the checked runtime export is Linux-only")
class BuildNativeCoreCandidate(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        runner = runpy.run_path(str(SCRIPTS / "export-native-headless.py"))
        cls.target, _ = runner["rust_toolchain"]()
        cls.revision = subprocess.check_output(
            ["git", "rev-parse", "HEAD"], cwd=REPO, text=True,
        ).strip()

    def invoke(self, prefix, revision=None):
        return subprocess.run(
            [sys.executable, SCRIPTS / "build-native-core-candidate.py",
             "--expect-revision", revision or self.revision,
             "--expect-target", self.target, "--output", prefix],
            cwd=prefix.parent, capture_output=True, timeout=360,
        )

    def test_build_publish_two_separate_verified_artifacts_and_manifest(self):
        with tempfile.TemporaryDirectory(prefix="core-pair-") as directory:
            root = Path(directory)
            prefix = root / "Complete local candidate"
            result = self.invoke(prefix)
            self.assertEqual(result.returncode, 0, result.stderr)
            report = json.loads(result.stdout)
            self.assertEqual(report["revision"], self.revision)
            self.assertEqual(report["target"], self.target)
            self.assertEqual({path.name for path in prefix.iterdir()},
                             {"runtime", "source-sdk", "candidate.json"})
            raw = (prefix / report["manifest"]).read_bytes()
            manifest = json.loads(raw)
            self.assertEqual(raw, (json.dumps(manifest, ensure_ascii=True, indent=2, sort_keys=True) + "\n").encode())
            self.assertEqual(manifest["revision"], self.revision)
            self.assertEqual(manifest["verified_native_target"], self.target)
            self.assertTrue(manifest["runtime"]["offline_rebuild_matched"])
            self.assertEqual(manifest["runtime"]["source"]["revision"], self.revision)
            self.assertEqual(manifest["source_sdk"]["offline_acceptance"]["host"], self.target)
            self.assertEqual(manifest["source_sdk"]["source_artifact_target"], "target-independent")
            for key, info in (("runtime", manifest["runtime"]), ("sdk", manifest["source_sdk"])):
                archive = prefix / report[key]
                self.assertEqual(archive.name, info["archive"])
                actual = hashlib.sha256(archive.read_bytes()).hexdigest()
                self.assertEqual(actual, info["sha256"])
                self.assertEqual(actual, report[f"{key}_sha256"])
                self.assertTrue(archive.with_suffix(".tar.sha256").is_file())
            provenance = prefix / "runtime" / manifest["runtime"]["provenance"]
            self.assertEqual(hashlib.sha256(provenance.read_bytes()).hexdigest(),
                             report["runtime_provenance_sha256"])
            self.assertNotIn(str(root).encode(), raw)
            self.assertFalse(list(root.glob(".simumonde-core-build-*")))
            repeated = self.invoke(prefix)
            self.assertNotEqual(repeated.returncode, 0)
            self.assertIn(b"new output directory", repeated.stderr)
            self.assertEqual((prefix / report["manifest"]).read_bytes(), raw)

    def test_refuse_wrong_revision_or_reserved_destination_before_publication(self):
        with tempfile.TemporaryDirectory(prefix="core-pair-refused-") as directory:
            root = Path(directory)
            reserved = root / "Reserved"
            reserved.mkdir()
            marker = reserved / "must remain"
            marker.write_bytes(b"belongs to operator")
            refused = self.invoke(reserved)
            self.assertNotEqual(refused.returncode, 0)
            self.assertEqual(refused.stdout, b"")
            self.assertIn(b"new output directory", refused.stderr)
            self.assertEqual(marker.read_bytes(), b"belongs to operator")
            self.assertEqual(list(reserved.iterdir()), [marker])
            missing = root / "Unavailable revision"
            refused = self.invoke(missing, revision="0" * len(self.revision))
            self.assertNotEqual(refused.returncode, 0)
            self.assertEqual(refused.stdout, b"")
            self.assertIn(b"does not match local checkout HEAD", refused.stderr)
            self.assertFalse(missing.exists())
            self.assertFalse(list(root.glob(".simumonde-core-build-*")))
