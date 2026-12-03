"""Verify clean checked export, independent rebuild, and refusal through CLI."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

REPO = Path(__file__).resolve().parents[2]


class CheckedRevision(unittest.TestCase):
    def test_exact_source_export_and_rebuild(self):
        with tempfile.TemporaryDirectory(prefix="simumonde-tested-revision-") as directory:
            root = Path(directory)
            clone = root / "repo"
            subprocess.run(["git", "clone", "--quiet", "--local", REPO, clone], check=True)
            revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=REPO, text=True).strip()
            subprocess.run(["git", "checkout", "--quiet", "--detach", revision], cwd=clone, check=True)
            original = root / "original"

            def invoke(*args):
                return subprocess.run(
                    [sys.executable, clone / "scripts/export-native-headless.py", *args],
                    cwd=root, capture_output=True, timeout=180,
                )

            def export(expected):
                return invoke("core", "--output-dir", original, "--expect-revision", expected)

            wrong = export("f" * len(revision))
            self.assertIn(b"does not match local HEAD", wrong.stderr)
            manifest = clone / "crates/simumonde-core/Cargo.toml"
            old = manifest.read_bytes()
            manifest.write_bytes(old + b"\n# test dirty relevant source\n")
            self.assertIn(b"dirty checked build input", export(revision).stderr)
            manifest.write_bytes(old)
            unknown = clone / "crates/simumonde-core/src/test-untracked.rs"
            unknown.write_bytes(b"// untracked")
            self.assertIn(b"untracked build inputs", export(revision).stderr)
            unknown.unlink()
            self.assertFalse(original.exists())

            result = export(revision)
            self.assertEqual(result.returncode, 0, result.stderr)
            details = json.loads(result.stdout)
            self.assertEqual(details["source"]["revision"], revision)
            self.assertEqual(len(details["source"]["input_sha256"]), 64)
            archive = Path(details["archive"])

            def rebuild(profile, expected):
                return invoke("rebuild-check", archive, "--expect", profile,
                              "--expect-revision", expected)

            before = {p.name: p.read_bytes() for p in original.iterdir()}
            self.assertNotEqual(rebuild("gameplay", revision).returncode, 0)
            self.assertNotEqual(rebuild("core", "f" * len(revision)).returncode, 0)
            matched = rebuild("core", revision)
            self.assertEqual(matched.returncode, 0, matched.stderr)
            self.assertEqual(json.loads(matched.stdout)["sha256"], details["sha256"])
            self.assertEqual({p.name: p.read_bytes() for p in original.iterdir()}, before)
