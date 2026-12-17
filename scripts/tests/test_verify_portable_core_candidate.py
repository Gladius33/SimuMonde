"""Receive a real isolated build without using the delivered executable or SDK."""
import hashlib
import io
import json
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import sys
import tarfile
import tempfile
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]
ROOT = SCRIPTS.parent


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


class PortableCoreRecipient(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        temp = tempfile.TemporaryDirectory(prefix="simumonde-core-recipient-test-")
        cls.addClassCleanup(temp.cleanup)
        cls.root = Path(temp.name)
        cls.candidate = cls.root / "candidate"
        cls.revision = subprocess.check_output(
            ["git", "-C", ROOT, "rev-parse", "HEAD"], text=True).strip()
        rustc = Path(subprocess.check_output(["rustup", "which", "rustc"], text=True).strip())
        cls.target = next(line[6:] for line in subprocess.check_output(
            [rustc, "-Vv"], text=True).splitlines() if line.startswith("host: "))
        result = subprocess.run(
            [sys.executable, SCRIPTS / "build-portable-core-candidate.py",
             "--expect-revision", cls.revision, "--expect-target", cls.target,
             "--rustc", rustc, "--output", cls.candidate],
            env=os.environ | {"CARGO_NET_OFFLINE": "true"}, capture_output=True, timeout=300)
        if result.returncode:
            raise RuntimeError(result.stderr.decode(errors="replace"))
        cls.pin = sha(cls.candidate / "candidate.json")
        cls.builder = runpy.run_path(str(SCRIPTS / "build-portable-core-candidate.py"))
        cls.runtime = f"simumonde-native-core-scenario-{cls.target}.tar"

    def verify(self, *, candidate=None, revision=None, pin=None, target=None):
        return subprocess.run(
            [sys.executable, SCRIPTS / "verify-portable-core-candidate.py",
             candidate or self.candidate, "--expect-revision", revision or self.revision,
             "--expect-target", target or self.target, "--receipt-sha256", pin or self.pin],
            cwd=self.root, capture_output=True, timeout=15)

    def rejected(self, result, detail):
        self.assertEqual((result.returncode, result.stdout), (2, b""))
        self.assertIn(detail, result.stderr)

    def snapshot(self):
        return {p.name: (sha(p), p.stat().st_mtime_ns) for p in self.candidate.iterdir()}

    def test_exact_candidate_checks_bytes_without_mutating_or_executing(self):
        before = self.snapshot()
        result = self.verify()
        self.assertEqual(result.returncode, 0, result.stderr)
        report = json.loads(result.stdout)
        self.assertEqual(report["status"], "verified_core_candidate_bytes")
        self.assertEqual(report["receipt_sha256"], self.pin)
        self.assertEqual(report["runtime_sha256"], before[self.runtime][0])
        self.assertFalse(report["runtime_executed"])
        self.assertFalse(report["sdk_built"])
        self.assertGreater(report["sdk_members_checked"], 4)
        self.assertFalse(report["publication_authorized"])
        self.assertEqual(self.snapshot(), before)
        self.assertEqual(set(self.root.iterdir()), {self.candidate})

    def test_static_verification_works_with_only_the_detached_recipient_helpers(self):
        manifest = runpy.run_path(str(SCRIPTS / "verify-portable-core-candidate.py"))
        with tempfile.TemporaryDirectory(dir=self.root) as tmp:
            detached = Path(tmp)
            for name in manifest["RECIPIENT_FILES"]:
                shutil.copyfile(SCRIPTS / name, detached / name)
            argv = [
                sys.executable, "-I", "-B", detached / "verify-portable-core-candidate.py",
                self.candidate, "--expect-revision", self.revision,
                "--expect-target", self.target, "--receipt-sha256", self.pin,
            ]
            before = self.snapshot()
            result = subprocess.run(argv, cwd=detached, capture_output=True, timeout=15)
            self.assertEqual(result.returncode, 0, result.stderr)
            report = json.loads(result.stdout)
            self.assertEqual(report["status"], "verified_core_candidate_bytes")
            self.assertFalse(report["runtime_executed"] or report["sdk_built"])
            (detached / "package-native-clock.py").unlink()
            missing = subprocess.run(argv, cwd=detached, capture_output=True, timeout=15)
            self.rejected(missing, b"trusted static verifier is incomplete")
            self.assertEqual(self.snapshot(), before)

    def test_detached_recipient_rehearses_both_exact_members(self):
        manifest = runpy.run_path(str(SCRIPTS / "verify-portable-core-candidate.py"))
        with tempfile.TemporaryDirectory(dir=self.root) as tmp:
            detached = Path(tmp)
            helpers = runpy.run_path(str(SCRIPTS / "rehearse-portable-core-candidate.py"))
            for name in (*manifest["RECIPIENT_FILES"], *helpers["REHEARSAL_FILES"]):
                shutil.copyfile(SCRIPTS / name, detached / name)
            argv = [
                sys.executable, "-I", "-B", detached / "rehearse-portable-core-candidate.py",
                self.candidate, "--expect-revision", self.revision,
                "--expect-target", self.target, "--receipt-sha256",
            ]
            before = self.snapshot()
            wrong = subprocess.run([*argv, "0" * 64], cwd=detached, capture_output=True, timeout=15)
            self.rejected(wrong, b"receipt differs")
            result = subprocess.run([*argv, self.pin], cwd=detached, capture_output=True, timeout=240)
            self.assertEqual(result.returncode, 0, result.stderr)
            report = json.loads(result.stdout)
            self.assertEqual(report["status"], "locally_rehearsed_trusted_core_pair")
            self.assertEqual(report["runtime_sha256"], before[self.runtime][0])
            self.assertEqual(report["runtime_smoke"], {
                "tick": 2, "debt_ms": 25, "reopened": True, "replayed_without_write": True,
            })
            self.assertEqual(report["sdk_offline"]["clock_receiver"]["ticks"], [2, 2, 3])
            self.assertEqual(report["sdk_offline"]["causal_exchange"], {
                "prefix_events": 2, "suffix_event_ids": [3, 4],
                "changed_prefix_refused": True, "read_only": True,
            })
            self.assertFalse(report["interchangeability_tested"] or report["publication_authorized"])
            (detached / "install-native-headless.py").unlink()
            missing = subprocess.run([*argv, self.pin], cwd=detached, capture_output=True, timeout=15)
            self.rejected(missing, b"trusted rehearsal helpers are incomplete")
            self.assertEqual(self.snapshot(), before)

    def test_wrong_pins_revision_target_and_mixed_sdk_refuse_without_receipt(self):
        self.rejected(self.verify(pin="0" * 64), b"receipt differs")
        self.rejected(self.verify(revision="1" * 40), b"another contract, revision or system")
        self.rejected(self.verify(target="riscv2-invalid"), b"operating system or architecture")
        with tempfile.TemporaryDirectory(dir=self.root) as tmp:
            directory = Path(tmp)
            for item in self.candidate.iterdir():
                (directory / item.name).write_bytes(item.read_bytes())
            sdk = next(directory.glob("simumonde-core-sdk-*.tar"))
            sdk.write_bytes(sdk.read_bytes() + b"x")
            sdk.with_suffix(".tar.sha256").write_text(f"{sha(sdk)}  {sdk.name}\n", encoding="ascii")
            self.rejected(self.verify(candidate=directory), b"checksum sidecar differs")

    def test_repinning_invalid_tar_or_noncanonical_receipt_does_not_pass(self):
        with tempfile.TemporaryDirectory(dir=self.root) as tmp:
            directory = Path(tmp)
            for item in self.candidate.iterdir():
                (directory / item.name).write_bytes(item.read_bytes())
            receipt = directory / "candidate.json"
            record = json.loads(receipt.read_bytes())
            receipt.write_text(json.dumps(record, indent=2), encoding="ascii")
            self.rejected(self.verify(candidate=directory, pin=sha(receipt)), b"not canonical")
            runtime = directory / self.runtime
            runtime.write_bytes(runtime.read_bytes() + b"\0" * 512)
            record["runtime_sha256"] = sha(runtime)
            runtime.with_suffix(".tar.sha256").write_bytes(
                f"{sha(runtime)}  {runtime.name}\n".encode("ascii"))
            receipt.write_bytes(self.builder["canonical"](record))
            self.rejected(self.verify(candidate=directory, pin=sha(receipt)), b"trailing bytes")
            unknown = directory / "foreign-file.txt"
            unknown.write_bytes(b"fixture")
            self.rejected(self.verify(candidate=directory, pin=sha(receipt)), b"file set")

    def test_repinned_sdk_cannot_add_a_dependency_build_script_or_false_source_label(self):
        packager = runpy.run_path(str(SCRIPTS / "package-native-core-sdk.py"))
        with tempfile.TemporaryDirectory(dir=self.root) as tmp:
            directory = Path(tmp)
            for item in self.candidate.iterdir():
                (directory / item.name).write_bytes(item.read_bytes())
            sdk = next(directory.glob("simumonde-core-sdk-*.tar"))
            receipt = directory / "candidate.json"
            record = json.loads(receipt.read_bytes())
            with tarfile.open(fileobj=io.BytesIO(sdk.read_bytes()), mode="r:") as archive:
                files = {m.name: archive.extractfile(m).read() for m in archive
                         if m.name != "SHA256SUMS"}
            cases = (
                ({"Cargo.toml": files["Cargo.toml"] + b'new-dependency = "1"\n'},
                 b"differs from the library-only contract"),
                ({"build.rs": b"fn main() {}\n"}, b"invalid received SDK archive member"),
                ({"SDK-SOURCE.json": files["SDK-SOURCE.json"].replace(
                    self.revision.encode("ascii"), b"0" * len(self.revision))},
                 b"source identity differs"),
                ({"Cargo.lock": files["Cargo.lock"] + b'\n[[package]]\nname = "extra"\nversion = "1.0.0"\n'},
                 b"lockfile is not the dependency-free library"),
            )
            for changed, expected in cases:
                with self.subTest(expected=expected):
                    raw, _ = packager["canonical_archive"](files | changed)
                    sdk.write_bytes(raw)
                    record["sdk_sha256"] = sha(sdk)
                    sdk.with_suffix(".tar.sha256").write_bytes(
                        f"{sha(sdk)}  {sdk.name}\n".encode("ascii"))
                    receipt.write_bytes(self.builder["canonical"](record))
                    self.rejected(self.verify(candidate=directory, pin=sha(receipt)), expected)


if __name__ == "__main__":
    unittest.main()
