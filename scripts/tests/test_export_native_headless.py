"""Build the three actual reduced products through the public selector."""
import hashlib
import json
from pathlib import Path
import runpy
import subprocess
import sys
import tarfile
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "export-native-headless.py"


class HeadlessExport(unittest.TestCase):
    def invoke(self, selection, destination):
        return subprocess.run(
            [sys.executable, SCRIPT, selection, "--output-dir", destination],
            capture_output=True, timeout=180,
        )

    def test_real_separate_native_products_and_refused_extra_output(self):
        module = runpy.run_path(str(SCRIPT))
        profiles = [
            ("core", "simumonde-scenario", {"simumonde-core"}, set(), "plans/smoke.plan"),
            ("gameplay", "simumonde-gameplay-needs", {"simumonde-legacy-needs"}, set(),
             "samples/archived.steps"),
            ("social", "simumonde-social", {"simumonde-agents", "simumonde-core"},
             {"navigation", "behavior", "social"}, "samples/ordered-social-contact-v0.4.126.tsv"),
        ]
        with tempfile.TemporaryDirectory(prefix="simumonde-export-selector-test-") as directory:
            root = Path(directory)
            invalid = self.invoke("operator", root / "invalid")
            self.assertNotEqual(invalid.returncode, 0)
            self.assertFalse((root / "invalid").exists())
            for profile, binary, crates, features, sample in profiles:
                with self.subTest(profile=profile):
                    destination = root / profile
                    result = self.invoke(profile, destination)
                    self.assertEqual(result.returncode, 0, result.stderr)
                    report = json.loads(result.stdout)
                    self.assertEqual(report["selection"], profile)
                    self.assertEqual(report["executable"], binary)
                    self.assertEqual(set(report["crates"]), crates)
                    self.assertEqual(set(report["features"]), features)
                    archive = Path(report["archive"])
                    checksum = archive.with_suffix(".tar.sha256")
                    self.assertEqual(set(destination.iterdir()), {archive, checksum})
                    with tarfile.open(archive, "r:") as stream:
                        self.assertEqual(set(stream.getnames()), {
                            "QUICKSTART.md", "SHA256SUMS", f"bin/{binary}", sample,
                        })
                    with archive.open("rb") as source:
                        actual = hashlib.file_digest(source, "sha256").hexdigest()
                    self.assertEqual(actual, report["sha256"])
                    self.assertEqual(checksum.read_text(encoding="ascii"), f"{actual}  {archive.name}\n")

                    refused = self.invoke(profile, destination)
                    self.assertNotEqual(refused.returncode, 0)
                    self.assertFalse(refused.stdout)
                    self.assertNotIn(b"Compiling", refused.stderr)
                    with archive.open("rb") as source:
                        self.assertEqual(hashlib.file_digest(source, "sha256").hexdigest(), actual)

                    unexpected = destination / "not-from-the-packager"
                    unexpected.write_bytes(b"keep")
                    with self.assertRaisesRegex(ValueError, "unexpected output"):
                        module["check_products"](
                            module["SELECTIONS"][profile], destination,
                            report["target"], {"archive": archive.name, "sha256": actual},
                        )
                    self.assertEqual(unexpected.read_bytes(), b"keep")
                    unexpected.unlink()
            self.assertEqual({path.name for path in root.iterdir()}, {"core", "gameplay", "social"})


if __name__ == "__main__":
    unittest.main()
