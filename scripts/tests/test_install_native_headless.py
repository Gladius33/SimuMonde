"""Exercise the local installer using actual Rust products, not mock binaries."""
import errno
import hashlib
import json
import os
from pathlib import Path
import platform
import runpy
import stat
import subprocess
import sys
import tarfile
import tempfile
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]
EXPORT = SCRIPTS / "export-native-headless.py"
INSTALL = SCRIPTS / "install-native-headless.py"


def call(script, *args, cwd=None, timeout=180, **kwargs):
    return subprocess.run(
        [sys.executable, script, *args], cwd=cwd,
        capture_output=True, timeout=timeout, **kwargs,
    )


@unittest.skipUnless(sys.platform == "linux" and platform.machine() == "x86_64"
                     and os.geteuid() != 0, "needs an unprivileged Linux x86_64 user")
class NativeHeadlessInstall(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.temp = tempfile.TemporaryDirectory(prefix="simumonde-install-test-")
        cls.addClassCleanup(cls.temp.cleanup)
        cls.root = Path(cls.temp.name)
        cls.artifacts = {}
        for profile in ("core", "gameplay", "social", "paired"):
            result = call(EXPORT, profile, "--output-dir", cls.root / f"exported-{profile}")
            if result.returncode:
                raise RuntimeError(result.stderr.decode())
            report = json.loads(result.stdout)
            if report["target"] != "x86_64-unknown-linux-gnu":
                raise unittest.SkipTest("requires Linux x86_64 GNU Rust compiler target")
            cls.artifacts[profile] = Path(report["archive"]), report

    def install(self, profile, archive, destination, *extra):
        return call(INSTALL, archive, "--expect", profile, "--destination", destination, *extra,
                    cwd=self.root, timeout=15)

    def verify_installed(self, profile, archive, prefix, *extra):
        return call(INSTALL, archive, "--expect", profile, "--verify-installed", prefix, *extra,
                    cwd=self.root, timeout=15)

    def test_read_only_paired_prefix_verifies_and_runs_outside_audited_tree(self):
        archive, metadata = self.artifacts["paired"]
        prefix = self.root / "verify-clean-paired"
        self.assertEqual(self.install("paired", archive, prefix).returncode, 0)
        provenance = archive.with_suffix(".tar.provenance.json")
        provenance_pin = hashlib.sha256(provenance.read_bytes()).hexdigest()
        pins = ("--expect-sha256", metadata["sha256"], "--expect-provenance-sha256", provenance_pin)
        paths = [prefix, *sorted(prefix.rglob("*"))]

        def stat_snapshot():
            return [(entry.name, (s.st_ino, s.st_atime_ns, s.st_mtime_ns, s.st_ctime_ns, s.st_size))
                    for entry in paths for s in [entry.stat()]]

        before = stat_snapshot()
        verified = self.verify_installed("paired", archive, prefix, *pins)
        self.assertEqual(verified.returncode, 0, verified.stderr)
        report = json.loads(verified.stdout)
        self.assertTrue(report["verified"])
        self.assertEqual(report["sha256"], metadata["sha256"])
        self.assertEqual(report["provenance_sha256"], provenance_pin)
        self.assertEqual(report["members"], json.loads(provenance.read_bytes())["archive"]["members"])
        self.assertEqual(stat_snapshot(), before)
        self.assertFalse(any(self.root.glob(".simumonde-install-*")))

        run_dir = self.root / "paired-verification-state"
        run_dir.mkdir()
        executable = prefix / report["executable"]
        executed = subprocess.run(
            [executable, "demo", "paired.bin"], cwd=run_dir, capture_output=True, timeout=10,
        )
        self.assertEqual(executed.returncode, 0, executed.stderr)
        self.assertIn(b"resumed\t", executed.stdout)
        baseline = (run_dir / "paired.bin").read_bytes()
        inspected = subprocess.run(
            [executable, "inspect", "paired.bin"], cwd=run_dir, capture_output=True, timeout=10,
        )
        self.assertEqual(inspected.returncode, 0, inspected.stderr)
        self.assertEqual((run_dir / "paired.bin").read_bytes(), baseline)
        self.assertEqual(inspected.stdout.splitlines()[1], b"inspect\t" + executed.stdout.splitlines()[-1].split(b"\t", 1)[1])
        self.assertEqual(self.verify_installed("paired", archive, prefix, *pins).stdout, verified.stdout)

    def test_installed_verification_rejects_bad_pin_tree_and_metadata(self):
        archive, metadata = self.artifacts["core"]
        prefix = self.root / "verify-negatives"
        self.assertEqual(self.install("core", archive, prefix).returncode, 0)
        pins = ("--expect-sha256", metadata["sha256"])

        def reject(path=prefix, extra=pins, profile="core"):
            failed = self.verify_installed(profile, archive, path, *extra)
            self.assertNotEqual(failed.returncode, 0, failed.stdout)
            self.assertFalse(failed.stdout)
            return failed.stderr

        self.assertIn(b"requires an independently expected archive", reject(extra=()))
        self.assertIn(b"independently expected SHA-256", reject(extra=("--expect-sha256", "0" * 64)))
        self.assertIn(b"provenance differs", reject(extra=(*pins, "--expect-provenance-sha256", "0" * 64)))
        self.assertIn(b"expected profile", reject(profile="paired"))

        extra = prefix / "foreign"
        extra.write_bytes(b"untouchable")
        self.assertIn(b"unexpected entry", reject())
        self.assertEqual(extra.read_bytes(), b"untouchable")
        extra.unlink()
        alias = self.root / "prefix-alias"
        alias.symlink_to(prefix)
        reject(path=alias)
        outside = self.root / "companion-copy"
        file = prefix / "QUICKSTART.md"
        data = file.read_bytes()
        outside.write_bytes(data)
        file.unlink()
        self.assertIn(b"missing installed entries", reject())
        file.symlink_to(outside)
        reject()
        self.assertTrue(file.is_symlink())
        file.unlink()
        os.link(outside, file)
        self.assertIn(b"link count", reject())
        file.unlink()
        os.mkfifo(file, 0o644)
        self.assertIn(b"wrong installed type", reject())
        file.unlink()
        file.write_bytes(data)
        file.chmod(0o600)
        self.assertIn(b"mode", reject())
        file.chmod(0o644)
        file.write_bytes(bytes((data[0] ^ 1,)) + data[1:])
        self.assertIn(b"differs from the verified archive", reject())
        file.write_bytes(data)

        actual_bin = self.root / "alias-target-bin"
        (prefix / "bin").rename(actual_bin)
        (prefix / "bin").symlink_to(actual_bin, target_is_directory=True)
        reject()
        self.assertTrue((prefix / "bin").is_symlink())
        (prefix / "bin").unlink()
        actual_bin.rename(prefix / "bin")
        good = self.verify_installed("core", archive, prefix, *pins)
        self.assertEqual(good.returncode, 0, good.stderr)

    def test_uninstall_plan_distinguishes_installed_matches_from_local_changes(self):
        archive, metadata = self.artifacts["paired"]
        prefix = self.root / "plan-paired"
        self.assertEqual(self.install("paired", archive, prefix).returncode, 0)
        pin = metadata["sha256"]

        def plan(*args):
            return call(INSTALL, archive, "--expect", "paired", "--plan-uninstall", prefix,
                        *args, cwd=self.root, timeout=15)

        self.assertNotEqual(plan().returncode, 0)
        first = plan("--expect-sha256", pin)
        self.assertEqual(first.returncode, 0, first.stderr)
        clean = json.loads(first.stdout)
        self.assertEqual(clean["removed"], 0)
        self.assertEqual(clean["preserve"], [])
        self.assertEqual(clean["missing"], [])
        self.assertEqual({r["path"] for r in clean["file_candidates"]},
                         {"bin/simumonde-paired-market", "QUICKSTART.md", "SHA256SUMS",
                          "samples/paired-market-lifecycle-v0.4.126.tsv"})
        readme = prefix / "QUICKSTART.md"
        readme.write_bytes(b"edited outside the installer")
        manifest = prefix / "SHA256SUMS"
        manifest.unlink()
        (prefix / "notes").mkdir()
        (prefix / "notes" / "important").write_bytes(b"undisturbed")
        sample = next((prefix / "samples").iterdir())
        moved = self.root / "plan-paired-external-sample"
        sample.rename(moved)
        sample.symlink_to(moved)
        tracked = (prefix, prefix / "bin", prefix / "samples", readme, sample,
                   prefix / "notes", prefix / "notes" / "important", moved)

        def metadata_snapshot():
            return [p.lstat() for p in tracked]

        before = metadata_snapshot()
        dirty = plan("--expect-sha256", pin)
        self.assertEqual(dirty.returncode, 0, dirty.stderr)
        result = json.loads(dirty.stdout)
        self.assertEqual(result["removed"], 0)
        self.assertEqual([r["path"] for r in result["file_candidates"]],
                         ["bin/simumonde-paired-market"])
        self.assertEqual([r["path"] for r in result["missing"]], ["SHA256SUMS"])
        self.assertEqual([r["path"] for r in result["preserve"]],
                         ["QUICKSTART.md", "notes", "samples/paired-market-lifecycle-v0.4.126.tsv"])
        self.assertEqual(metadata_snapshot(), before)
        self.assertEqual(plan("--expect-sha256", pin).stdout, dirty.stdout)
        self.assertTrue(sample.is_symlink())
        self.assertEqual((prefix / "notes" / "important").read_bytes(), b"undisturbed")
        self.assertEqual(readme.read_bytes(), b"edited outside the installer")

        crowd = prefix / "bin"
        external_bin = self.root / "plan-paired-external-bin"
        crowd.rename(external_bin)
        crowd.symlink_to(external_bin, target_is_directory=True)
        untrusted = plan("--expect-sha256", pin)
        self.assertEqual(untrusted.returncode, 0, untrusted.stderr)
        untrusted_report = json.loads(untrusted.stdout)
        self.assertEqual(untrusted_report["file_candidates"], [])
        self.assertIn({"path": "bin", "reason": "untrusted-directory"},
                      untrusted_report["preserve"])
        self.assertTrue(crowd.is_symlink())
        crowd.unlink()
        external_bin.rename(crowd)
        for index in range(65):
            (crowd / f"extra-{index}").touch()
        oversized = plan("--expect-sha256", pin)
        self.assertNotEqual(oversized.returncode, 0)
        self.assertFalse(oversized.stdout)
        self.assertIn(b"inventory bound", oversized.stderr)
        self.assertEqual(len(list(crowd.iterdir())), 66)

    def test_build_package_install_and_explicit_native_run_for_each_profile(self):
        for profile, (archive, metadata) in self.artifacts.items():
            with self.subTest(profile=profile):
                destination = self.root / f"installed-{profile}"
                before = {p.name: p.read_bytes() for p in archive.parent.iterdir()}
                result = self.install(profile, archive, destination, "--expect-sha256", metadata["sha256"])
                self.assertEqual(result.returncode, 0, result.stderr)
                report = json.loads(result.stdout)
                self.assertEqual(report["profile"], profile)
                self.assertEqual(report["target"], metadata["target"])
                self.assertEqual(report["sha256"], metadata["sha256"])
                stage_files = {
                    path.relative_to(destination).as_posix(): path
                    for path in destination.rglob("*") if path.is_file()
                }
                with tarfile.open(archive, "r:") as packed:
                    self.assertEqual(set(stage_files), set(packed.getnames()))
                    for name, installed in stage_files.items():
                        original = packed.extractfile(name).read()
                        self.assertEqual(installed.read_bytes(), original)
                        self.assertFalse(installed.is_symlink())
                        mode = stat.S_IMODE(installed.stat().st_mode)
                        self.assertEqual(mode, 0o755 if name == report["executable"] else 0o644)
                self.assertEqual({p.name: p.read_bytes() for p in archive.parent.iterdir()}, before)
                self.assertFalse(any(self.root.glob(".simumonde-install-*")))

                # Explicit test invocation, not part of installer execution.
                binary = destination / report["executable"]

                def run(*cmd, **kwargs):
                    invoked = subprocess.run(
                        [binary, *cmd], cwd=destination, capture_output=True, timeout=10, **kwargs,
                    )
                    self.assertEqual(invoked.returncode, 0, invoked.stderr)
                    return invoked.stdout

                if profile == "core":
                    run("init", "placed.bin", "50", "1", "plans/smoke.plan")
                    run("advance", "placed.bin", "installed-core-advance-01", "125")
                    self.assertTrue(run("status", "placed.bin"))
                elif profile == "gameplay":
                    run("init", "placed.bin", "28800", "4", "74")
                    run("run", "placed.bin", input=stage_files["samples/archived.steps"].read_bytes())
                    self.assertTrue(run("status", "placed.bin"))
                elif profile == "social":
                    run("init", "placed.bin", "meeting")
                    run("advance", "placed.bin", "1")
                    self.assertTrue(run("status", "placed.bin"))
                else:
                    output = run("demo", "placed.bin")
                    baseline = (destination / "placed.bin").read_bytes()
                    run("demo", "continuous.bin", "--uninterrupted")
                    self.assertEqual((destination / "continuous.bin").read_bytes(), baseline)
                    final = output.splitlines()[-1].split(b"\t", 1)[1]
                    self.assertIn(b"resumed\t", output)
                    self.assertEqual(run("inspect", "placed.bin").splitlines()[1], b"inspect\t" + final)
                    self.assertEqual((destination / "placed.bin").read_bytes(), baseline)
                self.assertTrue((destination / "placed.bin").is_file())

    def test_paired_fresh_build_reproduces_archive_and_scoped_inventory(self):
        archive, report = self.artifacts["paired"]
        result = call(EXPORT, "paired", "--output-dir", self.root / "paired-rebuild")
        self.assertEqual(result.returncode, 0, result.stderr)
        rebuilt = json.loads(result.stdout)
        other = Path(rebuilt["archive"])
        self.assertEqual(archive.read_bytes(), other.read_bytes())
        self.assertEqual(rebuilt["sha256"], report["sha256"])
        provenance = archive.with_suffix(".tar.provenance.json").read_bytes()
        self.assertEqual(provenance, other.with_suffix(".tar.provenance.json").read_bytes())
        inventory = json.loads(provenance)
        self.assertEqual(inventory["build"]["features"], ["behavior", "economy", "navigation", "social"])
        self.assertFalse(inventory["build"]["default_features"])
        self.assertEqual(
            {row["name"]: row["dependencies"] for row in inventory["components"]},
            {"simumonde-agents": ["simumonde-core"], "simumonde-core": []},
        )
        self.assertEqual(
            {row["name"] for row in inventory["archive"]["members"]},
            {"bin/simumonde-paired-market", "QUICKSTART.md", "SHA256SUMS",
             "samples/paired-market-lifecycle-v0.4.126.tsv"},
        )

    def test_bad_target_path_corruption_and_existing_targets_fail_closed(self):
        archive, metadata = self.artifacts["core"]
        negative = self.root / "negative"
        negative.mkdir(mode=0o700)
        wrong_target = negative / archive.name.replace("x86_64-", "aarch64-")
        wrong_target.write_bytes(archive.read_bytes())
        never = negative / "never-created"
        bad_target = self.install("core", wrong_target, never)
        self.assertIn(b"cannot be installed; expected x86_64", bad_target.stderr)
        self.assertNotEqual(bad_target.returncode, 0)
        self.assertFalse(never.exists())
        wrong_profile = self.install("social", archive, never)
        self.assertIn(b"expected profile social, found core", wrong_profile.stderr)
        self.assertFalse(never.exists())
        bad_digest = self.install("core", archive, never, "--expect-sha256", "0" * 64)
        self.assertIn(b"independently expected SHA-256", bad_digest.stderr)
        self.assertFalse(never.exists())

        # Advertise a freshly hashed archive whose inner member manifest has
        # been corrupted. Verifying the outer digest alone is insufficient.
        damaged = negative / archive.name
        bytes_ = bytearray(archive.read_bytes())
        with tarfile.open(archive, "r:") as package:
            manifest_offset = package.getmember("SHA256SUMS").offset_data
        bytes_[manifest_offset] = ord("a") if bytes_[manifest_offset] != ord("a") else ord("b")
        damaged.write_bytes(bytes_)
        damaged.with_suffix(".tar.sha256").write_text(
            f"{hashlib.sha256(bytes_).hexdigest()}  {damaged.name}\n", encoding="ascii",
        )
        damaged.with_suffix(".tar.provenance.json").write_bytes(
            archive.with_suffix(".tar.provenance.json").read_bytes()
        )
        rejected = self.install("core", damaged, never)
        self.assertIn(b"member checksum manifest differs", rejected.stderr)
        self.assertFalse(never.exists())

        # Canonical outer header/hash with a forbidden member path.
        exporter = runpy.run_path(str(EXPORT))
        packer = runpy.run_path(str(SCRIPTS / "package-native-clock.py"))
        selection = exporter["SELECTIONS"]["core"]
        with tarfile.open(archive, "r:") as package:
            binary = negative / "trusted-test-binary"
            binary.write_bytes(package.extractfile("bin/" + selection.executable).read())
        source = SCRIPTS.parent
        traversal = packer["write_archive"](
            [("../outside-installation", source / selection.guide_source, 0o644),
             (selection.sample, source / selection.sample_source, 0o644),
             ("bin/" + selection.executable, binary, 0o755)],
            negative / "traversal", selection.archive_profile, metadata["target"],
        )
        traversal.with_suffix(".tar.provenance.json").write_bytes(
            archive.with_suffix(".tar.provenance.json").read_bytes()
        )
        refused = self.install("core", traversal, never)
        self.assertIn(b"unexpected archive member", refused.stderr)
        self.assertFalse((negative / "outside-installation").exists())
        self.assertFalse(never.exists())

        source_link_dir = negative / "linked"
        source_link_dir.mkdir()
        source_link = source_link_dir / archive.name
        source_link.symlink_to(archive)
        self.assertNotEqual(self.install("core", source_link, never).returncode, 0)
        self.assertFalse(never.exists())
        existing = negative / "existing"
        existing.mkdir()
        sentinel = existing / "user-file"
        sentinel.write_bytes(b"untouched")
        self.assertNotEqual(self.install("core", archive, existing).returncode, 0)
        self.assertEqual({p.name: p.read_bytes() for p in existing.iterdir()}, {"user-file": b"untouched"})
        dangling = negative / "dangling"
        dangling.symlink_to(never)
        self.assertNotEqual(self.install("core", archive, dangling).returncode, 0)
        self.assertTrue(dangling.is_symlink())
        self.assertFalse(never.exists())
        self.assertFalse(any(negative.glob(".simumonde-install-*")))

    def test_atomic_publication_cannot_replace_even_an_empty_directory(self):
        rename = runpy.run_path(str(INSTALL))["rename_noreplace"]
        race = self.root / "race"
        race.mkdir()
        incoming = race / "staged"
        incoming.mkdir()
        (incoming / "owned").write_text("staged", encoding="ascii")
        competing = race / "winner"
        competing.mkdir()
        identity = competing.stat().st_ino
        descriptor = os.open(race, os.O_RDONLY | os.O_DIRECTORY)
        try:
            with self.assertRaises(OSError) as error:
                rename(descriptor, incoming.name, descriptor, competing.name)
            self.assertEqual(error.exception.errno, errno.EEXIST)
            self.assertEqual(competing.stat().st_ino, identity)
            self.assertFalse(any(competing.iterdir()))
            self.assertEqual((incoming / "owned").read_text(encoding="ascii"), "staged")
        finally:
            os.close(descriptor)
