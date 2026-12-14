"""Portable native process acceptance for the pinned scenario installer."""
import hashlib
import json
import os
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]


class InstallNativeCoreScenario(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        temp = tempfile.TemporaryDirectory(prefix="simumonde-native-install-test-")
        cls.addClassCleanup(temp.cleanup)
        cls.root = Path(temp.name)
        verify = runpy.run_path(str(SCRIPTS / "verify-native-core-scenario-bundle.py"))
        from types import SimpleNamespace
        cls.inputs, _ = verify["build_core"](SimpleNamespace(target=None), cls.root)
        cls.system, _ = verify["native_target"](cls.inputs.target)
        tools = runpy.run_path(str(SCRIPTS / "package-native-core-scenario.py"))
        cls.archive = tools["package"](cls.inputs.bin_dir, cls.root / "original", cls.inputs.target)
        cls.raw = cls.archive.read_bytes()
        cls.sha = hashlib.sha256(cls.raw).hexdigest()

    def install(self, prefix, *, archive=None, pin=None, smoke=False, target=None):
        command = [sys.executable, SCRIPTS / "install-native-core-scenario.py",
                   "--archive", archive or self.archive, "--prefix", prefix,
                   "--sha256", pin or self.sha, "--target", target or self.inputs.target]
        return subprocess.run(command + (["--smoke"] if smoke else []),
                              capture_output=True, timeout=30)

    def declined(self, result, detail):
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(result.stdout, b"")
        self.assertIn(detail, result.stderr)

    def test_explicit_smoke_then_use_installed_binary_and_preserve_existing(self):
        prefix = self.root / "Installed Scenario"
        install = self.install(prefix, smoke=True)
        self.assertEqual(install.returncode, 0, install.stderr)
        report = json.loads(install.stdout)
        self.assertEqual(report["sha256"], self.sha)
        self.assertEqual(report["smoke"], {"debt_ms": 25, "reopened": True,
                                           "replayed_without_write": True, "tick": 2})
        cli = prefix / report["binary"]
        checkpoint = self.root / "operator state"

        def run(*values):
            return json.loads(subprocess.check_output([cli, *values], cwd=self.root, timeout=12))

        run("init", checkpoint, "50", "1", prefix / "plans/smoke.plan")
        first = run("advance", checkpoint, "installed-test-01", "200")
        self.assertEqual(first["result"]["state"]["registers"], ["8", "69", "0", "0"])
        before = checkpoint.read_bytes()
        self.assertEqual(run("verify", checkpoint)["state"]["tick"], 4)
        self.declined(self.install(prefix), b"already exists")
        self.assertEqual(checkpoint.read_bytes(), before)
        self.assertEqual(self.archive.read_bytes(), self.raw)
        self.assertEqual(cli.read_bytes(), (self.inputs.bin_dir / cli.name).read_bytes())
        self.assertEqual(set(report["members"]), {"QUICKSTART.md", "SHA256SUMS",
                                                   "plans/smoke.plan", report["binary"]})
        no_exec = self.install(self.root / "Without smoke")
        self.assertEqual(no_exec.returncode, 0, no_exec.stderr)
        self.assertIsNone(json.loads(no_exec.stdout)["smoke"])

    def test_detached_checkpoint_receipt_from_an_independently_installed_prefix(self):
        producer = self.root / "Producer prefix"
        recipient = self.root / "Independent recipient prefix"
        for prefix in (producer, recipient):
            installed = self.install(prefix)
            self.assertEqual(installed.returncode, 0, installed.stderr)
            binary = json.loads(installed.stdout)["binary"]
        private = self.root / "Only producer sees"
        public = self.root / "Only recipient sees"
        for directory in (private, public):
            directory.mkdir()

        def run(prefix, cwd, *args):
            return subprocess.run([prefix / binary, *args], cwd=cwd,
                                  capture_output=True, timeout=12)

        initialized = run(producer, private, "init", "original", "50", "1",
                          producer / "plans/smoke.plan")
        self.assertEqual(initialized.returncode, 0, initialized.stderr)
        first = run(producer, private, "advance", "original", "handoff-first-0001", "125")
        self.assertEqual(first.returncode, 0, first.stderr)
        second = run(producer, private, "advance", "original", "handoff-next-0001", "75")
        self.assertEqual(second.returncode, 0, second.stderr)
        saved = (private / "original").read_bytes()
        moved = public / "received"
        moved.write_bytes(saved)
        (private / "original").unlink()

        accepted = run(recipient, public, "verify-advance-receipt", "received", "handoff-first-0001", "125")
        self.assertEqual(accepted.returncode, 0, accepted.stderr)
        self.assertEqual(json.loads(accepted.stdout),
                         {"schema": "simumonde-scenario-advance-receipt-v1", "matched": True})
        wrong = run(recipient, public, "verify-advance-receipt", "received", "handoff-first-0001", "126")
        self.assertNotEqual(wrong.returncode, 0)
        self.assertEqual(wrong.stdout, b"")
        self.assertEqual(moved.read_bytes(), saved)
        self.assertEqual(list(public.iterdir()), [moved])
        self.assertEqual(self.archive.read_bytes(), self.raw)

    def test_wrong_target_pin_corruption_and_rehashed_trailing_member_never_install(self):
        rejected = self.root / "Rejected prefix"
        self.declined(self.install(rejected, target="z99-impossible"), b"operating system or architecture")
        self.declined(self.install(rejected, pin="0" * 64), b"sidecar")
        corrupt_dir = self.root / "corrupt"
        corrupt_dir.mkdir()
        archive = corrupt_dir / self.archive.name
        sidecar = archive.with_suffix(".tar.sha256")
        raw = bytearray(self.raw)
        raw[-1] ^= 1
        archive.write_bytes(raw)
        sidecar.write_bytes(f"{self.sha}  {archive.name}\n".encode("ascii"))
        self.declined(self.install(rejected, archive=archive), b"archive bytes")
        extra = self.raw + b"\0" * 512
        pin = hashlib.sha256(extra).hexdigest()
        archive.write_bytes(extra)
        sidecar.write_bytes(f"{pin}  {archive.name}\n".encode("ascii"))
        self.declined(self.install(rejected, archive=archive, pin=pin), b"trailing bytes")
        self.assertFalse(rejected.exists())
        self.assertFalse(list(self.root.glob(".simumonde-stage-*")))

    def test_pinned_structural_bundle_with_non_native_binary_refused_before_smoke(self):
        packager = runpy.run_path(str(SCRIPTS / "package-native-core-scenario.py"))
        bins = self.root / "wrong binary"
        bins.mkdir()
        (bins / packager["executable_name"](self.inputs.target)).write_bytes(b"X" * 64)
        archive = packager["package"](bins, self.root / "wrong executable", self.inputs.target)
        pin = hashlib.sha256(archive.read_bytes()).hexdigest()
        prefix = self.root / "Not a native executable"
        rejected = self.install(prefix, archive=archive, pin=pin, smoke=True)
        self.declined(rejected, b"executable")
        self.assertNotIn(b"Command", rejected.stderr)
        self.assertFalse(prefix.exists())
        self.assertFalse(list(self.root.glob(".simumonde-stage-*")))

    def test_native_publication_cannot_replace_racing_empty_directory(self):
        installer = runpy.run_path(str(SCRIPTS / "install-native-core-scenario.py"))
        stage = self.root / "Race staging"
        prefix = self.root / "Existing empty prefix"
        stage.mkdir()
        marker = stage / "marker"
        marker.write_bytes(b"prepared")
        prefix.mkdir()
        with self.assertRaises(OSError):
            installer["publish_noreplace"](stage, prefix, self.system)
        self.assertEqual(list(prefix.iterdir()), [])
        self.assertEqual(marker.read_bytes(), b"prepared")

    def audit(self, command, prefix, pin=None):
        return subprocess.run([sys.executable, SCRIPTS / "audit-native-core-scenario.py",
                               command, "--archive", self.archive, "--prefix", prefix,
                               "--target", self.inputs.target, "--sha256", pin or self.sha],
                              capture_output=True, timeout=30)

    def link_directory(self, path, target):
        if os.name == "nt":
            # Use an ordinary directory junction in our private fixture so
            # the case does not depend on Windows Developer Mode or elevation.
            result = subprocess.run(["cmd.exe", "/d", "/c", "mklink", "/J", path, target],
                                    check=False, capture_output=True, timeout=12)
            self.assertEqual(result.returncode, 0, (result.stdout, result.stderr))
            self.assertTrue(path.lstat().st_file_attributes & 0x0400)  # FILE_ATTRIBUTE_REPARSE_POINT
        else:
            path.symlink_to(target, target_is_directory=True)

    def removal_link_reason(self):
        return "reparse-point-not-followed" if os.name == "nt" else "symlink-not-followed"

    @unittest.skipUnless(os.name in {"posix", "nt"}, "native no-follow backend required")
    def test_installed_prefix_audit_and_divergent_dry_run_never_write(self):
        prefix = self.root.resolve() / "Read-only audit"
        install = self.install(prefix)
        self.assertEqual(install.returncode, 0, install.stderr)
        binary = json.loads(install.stdout)["binary"]
        valid = self.audit("verify-prefix", prefix)
        self.assertEqual(valid.returncode, 0, valid.stderr)
        intact = json.loads(valid.stdout)
        self.assertEqual(intact["status"], "intact")
        self.assertFalse(intact["writes"])
        if os.name == "nt":
            self.assertEqual(intact["permission_model"], "windows-no-posix-mode")
        self.assertEqual({row["path"] for row in intact["exact_files"]},
                         {"QUICKSTART.md", "SHA256SUMS", binary, "plans/smoke.plan"})

        quickstart = prefix / "QUICKSTART.md"
        text = quickstart.read_bytes()
        modified = bytes([text[0] ^ 1]) + text[1:]
        quickstart.write_bytes(modified)  # Keep the same size; require a content check.
        (prefix / "SHA256SUMS").unlink()
        external = self.root.resolve() / "Unrelated directory"
        external.mkdir()
        secret = external / "secret"
        secret.write_bytes(b"untouched external content")
        self.link_directory(prefix / "foreign", external)
        foreign = prefix / "foreign directory"
        foreign.mkdir()
        (foreign / "never scan").write_bytes(b"untouched nested content")
        original_plan = prefix / "plans/smoke.plan"
        os.link(original_plan, self.root.resolve() / "shared plan")
        binary_bytes = (prefix / binary).read_bytes()

        failed_verify = self.audit("verify-prefix", prefix)
        preview = self.audit("plan-removal", prefix)
        self.assertEqual((failed_verify.returncode, preview.returncode), (2, 2), preview.stderr)
        report = json.loads(preview.stdout)
        self.assertEqual(report["status"], "diverged")
        self.assertFalse(report["writes"])
        self.assertEqual(report["removal_candidates"],
                         [{"path": binary, "sha256": hashlib.sha256(binary_bytes).hexdigest()}])
        self.assertEqual(report["missing"], ["SHA256SUMS"])
        self.assertEqual(report["blocked"], [])
        self.assertEqual({row["path"]: row["reason"] for row in report["preserve"]}, {
            "QUICKSTART.md": "content-differs",
            "foreign": ("foreign-path-not-traversed" if os.name == "nt" else self.removal_link_reason()),
            "foreign directory": "foreign-path-not-traversed", "plans/smoke.plan": "shared-hardlink",
        })
        self.assertEqual(secret.read_bytes(), b"untouched external content")
        self.assertEqual((foreign / "never scan").read_bytes(), b"untouched nested content")
        self.assertEqual(quickstart.read_bytes(), modified)
        self.assertEqual((prefix / binary).read_bytes(), binary_bytes)
        self.assertFalse((prefix / "SHA256SUMS").exists())

    @unittest.skipUnless(os.name in {"posix", "nt"}, "native no-follow backend required")
    def test_prefix_and_expected_subdirectory_symlinks_are_not_followed(self):
        prefix = self.root.resolve() / "Audit root"
        install = self.install(prefix)
        self.assertEqual(install.returncode, 0, install.stderr)
        alias = self.root.resolve() / "Prefix alias"
        self.link_directory(alias, prefix)
        external = self.root.resolve() / "External bin"
        (prefix / "bin").rename(external)
        self.link_directory(prefix / "bin", external)
        vacuum = self.audit("plan-removal", prefix)
        self.assertEqual(vacuum.returncode, 2, vacuum.stderr)
        report = json.loads(vacuum.stdout)
        self.assertEqual(report["preserve"], [{"path": "bin", "reason": self.removal_link_reason()}])
        self.assertEqual(report["blocked"], [json.loads(install.stdout)["binary"]])
        self.assertNotIn("bin", {row["path"] for row in report["removal_candidates"]})
        entry = prefix / "bin"
        if os.name == "nt":
            self.assertTrue(entry.lstat().st_file_attributes & 0x0400)
        else:
            self.assertTrue(entry.is_symlink())
        self.assertTrue((external / Path(json.loads(install.stdout)["binary"]).name).is_file())
        denied = self.audit("plan-removal", alias)
        self.assertEqual(denied.returncode, 1)
        self.declined(denied, b"audit refused")
        denied_pin = self.audit("verify-prefix", prefix, pin="0" * 64)
        self.assertEqual(denied_pin.returncode, 1)
        self.declined(denied_pin, b"sidecar")


    @unittest.skipUnless(os.name in {"posix", "nt"}, "native no-follow backend required")
    def test_inventory_limit_fails_closed_without_writing(self):
        prefix = self.root.resolve() / "Bounded audit inventory"
        install = self.install(prefix)
        self.assertEqual(install.returncode, 0, install.stderr)
        marker = prefix / "QUICKSTART.md"
        before = marker.read_bytes()
        for index in range(65):
            (prefix / f"preserve-{index:02}").write_bytes(b"keep")
        counts = len(list(prefix.iterdir()))
        self.declined(self.audit("plan-removal", prefix), b"inventory exceeds 64")
        self.assertEqual(len(list(prefix.iterdir())), counts)
        self.assertEqual(marker.read_bytes(), before)
        self.assertEqual((prefix / "preserve-64").read_bytes(), b"keep")
