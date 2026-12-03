"""Prove a real paired local delivery candidate without changing either artifact."""

import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

REPO = Path(__file__).resolve().parents[2]
SCRIPTS = REPO / "scripts"
EXPORT = SCRIPTS / "export-native-headless.py"
SDK = SCRIPTS / "package-native-core-sdk.py"
PREPARE = SCRIPTS / "prepare-native-core-candidate.py"


def call(script, *args):
    return subprocess.run(
        [sys.executable, script, *args], cwd=REPO, capture_output=True, timeout=360,
        env=os.environ | {"RUSTUP_TOOLCHAIN": "1.100.1", "CARGO_NET_OFFLINE": "true"},
    )


def pin(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


@unittest.skipUnless(sys.platform == "linux" and shutil.which("rustup") and shutil.which("git"),
                     "requires a native Linux checkout and preinstalled Rust 1.100.1")
class CoreCandidate(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        rust = subprocess.run(
            ["rustup", "run", "1.100.1", "rustc", "-V"], capture_output=True, timeout=15,
        )
        if rust.returncode:
            raise unittest.SkipTest("requires preinstalled Rust 1.100.1")
        temp = tempfile.TemporaryDirectory()
        cls.addClassCleanup(temp.cleanup)
        cls.root = Path(temp.name)
        cls.revision = subprocess.check_output(
            ["git", "-C", REPO, "rev-parse", "HEAD"], text=True, timeout=15,
        ).strip()
        runtime = call(EXPORT, "core", "--expect-revision", cls.revision,
                       "--output-dir", cls.root / "runtime")
        if runtime.returncode:
            raise RuntimeError(runtime.stderr.decode())
        detail = json.loads(runtime.stdout)
        cls.runtime = Path(detail["archive"])
        cls.target = detail["target"]
        sdk = call(SDK, "export", "--expect-revision", cls.revision,
                   "--output-dir", cls.root / "sdk")
        if sdk.returncode:
            raise RuntimeError(sdk.stderr.decode())
        cls.sdk = Path(json.loads(sdk.stdout)["archive"])

    def preflight(self, output, *, runtime=None, sdk=None, runtime_pin=None,
                  provenance_pin=None, sdk_pin=None, target=None):
        runtime = runtime or self.runtime
        sdk = sdk or self.sdk
        return call(
            PREPARE,
            "--runtime", runtime,
            "--runtime-sha256", runtime_pin or pin(runtime),
            "--runtime-provenance-sha256", provenance_pin or pin(runtime.with_suffix(".tar.provenance.json")),
            "--sdk", sdk, "--sdk-sha256", sdk_pin or pin(sdk),
            "--expect-revision", self.revision, "--expect-target", target or self.target,
            "--output", output,
        )

    def test_candidate_exactly_rebuilds_both_artifacts_and_manifest_is_reproducible(self):
        first = self.root / "candidate-a.json"
        second = self.root / "candidate-b.json"
        prior = {item: pin(item) for item in [
            *self.runtime.parent.iterdir(), *self.sdk.parent.iterdir(),
        ]}
        generated = self.preflight(first)
        self.assertEqual(generated.returncode, 0, generated.stderr)
        self.assertEqual(generated.stdout, first.read_bytes())
        again = self.preflight(second)
        self.assertEqual(again.returncode, 0, again.stderr)
        self.assertEqual(first.read_bytes(), second.read_bytes())

        result = json.loads(generated.stdout)
        self.assertEqual(result["format"], "simumonde-core-delivery-candidate-v1")
        self.assertEqual(result["revision"], self.revision)
        self.assertEqual(result["verified_native_target"], self.target)
        self.assertTrue(result["runtime"]["offline_rebuild_matched"])
        self.assertEqual(result["runtime"]["source"]["revision"], self.revision)
        self.assertEqual(result["runtime"]["sha256"], pin(self.runtime))
        self.assertEqual(result["source_sdk"]["sha256"], pin(self.sdk))
        self.assertEqual(result["source_sdk"]["source_artifact_target"], "target-independent")
        self.assertEqual(result["source_sdk"]["offline_acceptance"]["host"], self.target)
        self.assertEqual(result["source_sdk"]["offline_acceptance"]["values_after_init_step_reopen_step"],
                         [1, 2, 2, 3])
        self.assertNotIn(str(self.root), first.read_text(encoding="ascii"))
        refused = self.preflight(first)
        self.assertNotEqual(refused.returncode, 0)
        self.assertFalse(refused.stdout)
        self.assertEqual(first.read_bytes(), generated.stdout)
        self.assertEqual({item: pin(item) for item in prior}, prior)

    def test_wrong_pins_targets_and_forged_source_record_fail_without_output(self):
        output = self.root / "never-published.json"
        wrong_target = ("aarch64-unknown-linux-gnu" if self.target.startswith("x86_64")
                        else "x86_64-unknown-linux-gnu")
        for extra, reason in [
            ({"target": wrong_target}, b"native Rust host"),
            ({"runtime_pin": "0" * 64}, b"runtime archive differs"),
            ({"sdk_pin": "0" * 64}, b"SDK archive differs"),
            ({"provenance_pin": "0" * 64}, b"runtime provenance differs"),
        ]:
            with self.subTest(extra=extra):
                failed = self.preflight(output, **extra)
                self.assertNotEqual(failed.returncode, 0, failed.stdout)
                self.assertFalse(failed.stdout)
                self.assertIn(reason, failed.stderr)
                self.assertFalse(output.exists())

        directory = self.root / "forged-runtime"
        shutil.copytree(self.runtime.parent, directory)
        runtime = directory / self.runtime.name
        provenance = runtime.with_suffix(".tar.provenance.json")
        record = json.loads(provenance.read_bytes())
        record["source"]["input_sha256"] = "0" * 64
        forged = (json.dumps(record, ensure_ascii=True, indent=2, sort_keys=True) + "\n").encode()
        provenance.write_bytes(forged)
        # Its canonical shape and caller pins are internally valid: only an
        # independent rebuild should disprove the changed source assertion.
        failure = self.preflight(output, runtime=runtime)
        self.assertNotEqual(failure.returncode, 0, failure.stdout)
        self.assertFalse(failure.stdout)
        self.assertIn(b"rebuild artifact or provenance differs", failure.stderr)
        self.assertFalse(output.exists())
        self.assertEqual(provenance.read_bytes(), forged)

    def test_rejects_a_valid_sdk_for_another_trusted_commit(self):
        # CI deliberately checks out a shallow tip. Make a second trusted
        # revision in scratch without relying on or changing its history.
        fixture = self.root / "alternate-sdk-source"
        git = ["git", "-C", fixture]
        subprocess.run(["git", "init", "--quiet", fixture], check=True, timeout=15)
        subprocess.run([*git, "fetch", "--quiet", "--depth=1", "--no-tags",
                        str(REPO), self.revision], check=True, timeout=60)
        subprocess.run([*git, "checkout", "--quiet", "--detach", "FETCH_HEAD"],
                       check=True, timeout=20)
        subprocess.run([*git, "-c", "user.name=SDK test", "-c",
                        "user.email=sdk-test@invalid.example", "commit", "--quiet",
                        "--allow-empty", "-m", "Alternate SDK test revision"],
                       check=True, timeout=15)
        other = subprocess.check_output([*git, "rev-parse", "HEAD"], text=True, timeout=15).strip()
        self.assertNotEqual(other, self.revision)
        sdk = call(fixture / "scripts" / SDK.name, "export", "--expect-revision", other,
                   "--output-dir", self.root / "other-revision-sdk")
        self.assertEqual(sdk.returncode, 0, sdk.stderr)
        elsewhere = Path(json.loads(sdk.stdout)["archive"])
        saved = elsewhere.read_bytes()
        destination = self.root / "mixed-revisions.json"
        failed = self.preflight(destination, sdk=elsewhere)
        self.assertNotEqual(failed.returncode, 0, failed.stdout)
        self.assertFalse(failed.stdout)
        self.assertIn(b"not the exact canonical archive of the trusted revision", failed.stderr)
        self.assertFalse(destination.exists())
        self.assertEqual(elsewhere.read_bytes(), saved)
