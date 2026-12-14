"""One P01 review must fail closed even when a replacement kit is repinned."""

import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from test_p01_native_header import fixture as native_image
from test_p01_standalone_sbom import fixture as kit_bytes, REV, SCRIPTS, sha

TARGET = "x86_64-pc-windows-msvc"


class RecipientKitReview(unittest.TestCase):
    def build(self, root, *, image=None, installer=None):
        options = {"image": native_image(TARGET) if image is None else image}
        if installer is not None:
            options["installer"] = installer
        raw, outer, inner = kit_bytes(**options)
        kit = root / "kit.zip"
        kit.write_bytes(raw)
        output = subprocess.run(
            [sys.executable, "-B", SCRIPTS / "p01-standalone-sbom.py", kit,
             "--kit-sha256", sha(raw), "--expect-revision", REV, "--expect-target", TARGET],
            check=True, capture_output=True, timeout=15)
        bom = root / "inventory.cdx.json"
        bom.write_bytes(output.stdout)
        return kit, bom, sha(raw), sha(outer["install-p01-runtime.py"]), sha(inner["simumonde-medical.exe"])

    def invoke(self, kit, bom, pin, installer, revision=REV):
        return subprocess.run(
            [sys.executable, "-B", SCRIPTS / "review-p01-recipient-kit.py", kit,
             "--kit-sha256", pin, "--installer-sha256", installer, "--bom", bom,
             "--expect-revision", revision, "--expect-target", TARGET],
            capture_output=True, timeout=15)

    def rejected(self, result, detail):
        self.assertEqual((result.returncode, result.stdout), (2, b""))
        self.assertIn(detail, result.stderr)

    def test_exact_p01_review_binds_all_bytes_without_executing_them(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            kit, bom, pin, installer, binary = self.build(root)
            before = {p.name: p.read_bytes() for p in root.iterdir()}
            run = self.invoke(kit, bom, pin, installer)
            self.assertEqual(run.returncode, 0, run.stderr)
            report = json.loads(run.stdout)
            self.assertEqual(report["bom_sha256"], sha(before[bom.name]))
            self.assertEqual(report["kit_sha256"], pin)
            self.assertEqual(report["installer_sha256"], installer)
            self.assertEqual(report["binary_sha256"], binary)
            self.assertEqual(report["packaged_file_count"], 8)
            self.assertEqual(report["native_header"], {"format": "pe32-plus", "architecture": "x86_64"})
            self.assertEqual(report["composition"], "incomplete")
            self.assertEqual(report["publication_status"], "not-authorized-by-this-record")
            for key in ("packaged_content_executed", "host_abi_qualified", "clinical_validation"):
                self.assertIs(report[key], False)
            self.assertEqual(self.invoke(kit, bom, pin, installer).stdout, run.stdout)
            self.assertEqual({p.name: p.read_bytes() for p in root.iterdir()}, before)

    def test_repinning_a_replacement_installer_or_bom_does_not_authorize_review(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            _, _, _, trusted, _ = self.build(root)
            kit, bom, pin, replacement, _ = self.build(root, installer=b"raise RuntimeError('replacement')")
            self.assertNotEqual(replacement, trusted)
            self.rejected(self.invoke(kit, bom, pin, trusted), b"independent installer pin")
            bom.write_bytes(bom.read_bytes() + b"\n")
            self.rejected(self.invoke(kit, bom, pin, replacement), b"BOM does not match")

    def test_correct_digests_and_bom_do_not_override_the_native_target(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            kit, bom, pin, installer, _ = self.build(root, image=native_image("aarch64-pc-windows-msvc"))
            self.rejected(self.invoke(kit, bom, pin, installer), b"architecture")


if __name__ == "__main__":
    unittest.main()
