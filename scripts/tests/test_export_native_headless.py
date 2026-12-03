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

    def inspect(self, source, profile, cwd):
        return subprocess.run(
            [sys.executable, SCRIPT, "inspect", source, "--expect", profile],
            cwd=cwd, capture_output=True, timeout=8,
        )

    def test_read_only_inspection_rejects_bad_profile_companion_binary_path_and_sidecar(self):
        module = runpy.run_path(str(SCRIPT))
        packer = runpy.run_path(str(SCRIPT.parent / "package-native-clock.py"))
        with tempfile.TemporaryDirectory(prefix="simumonde-inspection-test-") as directory:
            root = Path(directory)
            actual = {}
            for profile in "core", "gameplay":
                result = self.invoke(profile, root / profile)
                self.assertEqual(result.returncode, 0, result.stderr)
                actual[profile] = json.loads(result.stdout)
            core = actual["core"]
            core_tar = Path(core["archive"])
            good = self.inspect(core_tar, "core", root)
            self.assertEqual(good.returncode, 0, good.stderr)
            identifiers = json.loads(good.stdout)
            self.assertEqual(identifiers["format"], "simumonde-headless-ustar-v1")
            self.assertEqual(identifiers["sha256"], core["sha256"])
            mismatched = self.inspect(core_tar, "gameplay", root)
            self.assertNotEqual(mismatched.returncode, 0)
            self.assertIn(b"expected profile gameplay", mismatched.stderr)

            # Read original payload bytes without extracting or executing.
            data = {}
            for profile, record in actual.items():
                with tarfile.open(record["archive"], "r:") as archive:
                    data[profile] = archive.extractfile("bin/" + record["executable"]).read()
            binary = root / "binary"
            binary.write_bytes(data["core"])
            swapped = root / "swapped"
            swapped.write_bytes(data["gameplay"])
            selected = module["SELECTIONS"]["core"]
            source = SCRIPT.parent.parent
            guide = source / selected.guide_source
            sample = source / selected.sample_source
            cases = [
                ("traversal", [("../outside", guide, 0o644), (selected.sample, sample, 0o644),
                                ("bin/" + selected.executable, binary, 0o755)],
                 b"unexpected archive member"),
                ("wrong-module", [("QUICKSTART.md", guide, 0o644), (selected.sample, sample, 0o644),
                                   ("bin/" + selected.executable, swapped, 0o755)],
                 b"selected module marker"),
                ("wrong-revision", [("QUICKSTART.md", sample, 0o644), (selected.sample, sample, 0o644),
                                     ("bin/" + selected.executable, binary, 0o755)],
                 b"unsupported companion revision"),
            ]
            for name, members, error in cases:
                challenge = packer["write_archive"](
                    members, root / name, selected.archive_profile, core["target"],
                )
                before = {path.name: path.read_bytes() for path in challenge.parent.iterdir()}
                refused = self.inspect(challenge, "core", root)
                self.assertNotEqual(refused.returncode, 0)
                self.assertIn(error, refused.stderr)
                self.assertFalse(refused.stdout)
                self.assertEqual({path.name: path.read_bytes() for path in challenge.parent.iterdir()},
                                 before)

            tamper_dir = root / "bad-manifest"
            tamper_dir.mkdir()
            tampered = tamper_dir / core_tar.name
            raw = bytearray(core_tar.read_bytes())
            with tarfile.open(core_tar, "r:") as archive:
                manifest_offset = archive.getmember("SHA256SUMS").offset_data
            raw[manifest_offset] = ord("1") if raw[manifest_offset] == ord("0") else ord("0")
            tampered.write_bytes(raw)
            tampered.with_suffix(".tar.sha256").write_text(
                f"{hashlib.sha256(raw).hexdigest()}  {tampered.name}\n", encoding="ascii",
            )
            rejected = self.inspect(tampered, "core", root)
            self.assertNotEqual(rejected.returncode, 0)
            self.assertIn(b"member checksum manifest differs", rejected.stderr)
            self.assertEqual(tampered.read_bytes(), raw)

            bad_sidecar = core_tar.with_suffix(".tar.sha256")
            bad_sidecar.write_bytes(f"{'0' * 64}  {core_tar.name}\n".encode("ascii"))
            invalid = self.inspect(core_tar, "core", root)
            self.assertNotEqual(invalid.returncode, 0)
            self.assertIn(b"outer archive checksum differs", invalid.stderr)
            with core_tar.open("rb") as stream:
                self.assertEqual(hashlib.file_digest(stream, "sha256").hexdigest(), core["sha256"])
            self.assertFalse((root / "outside").exists())
            self.assertFalse((root / "bin").exists())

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
                    provenance = Path(report["provenance"])
                    self.assertEqual(set(destination.iterdir()), {archive, checksum, provenance})
                    raw = provenance.read_bytes()
                    self.assertNotIn(str(SCRIPT.parent.parent).encode(), raw)
                    self.assertNotIn(b"path+file:", raw)
                    document = json.loads(raw)
                    self.assertEqual(document["profile"], profile)
                    self.assertEqual(set(document["build"]["features"]), features)
                    self.assertEqual({row["name"] for row in document["components"]}, crates)
                    self.assertEqual(document["archive"]["sha256"], report["sha256"])
                    expected_edges = {"simumonde-agents": ["simumonde-core"]} if profile == "social" else {}
                    self.assertEqual({row["name"]: row["dependencies"] for row in document["components"]
                                      if row["dependencies"]}, expected_edges)
                    audited = subprocess.run(
                        [sys.executable, SCRIPT, "inspect", archive, "--expect", profile, "--with-provenance"],
                        cwd=root, capture_output=True, timeout=8,
                    )
                    self.assertEqual(audited.returncode, 0, audited.stderr)
                    self.assertEqual(json.loads(audited.stdout)["provenance"], document)
                    self.assertEqual(provenance.read_bytes(), raw)

                    rerun = self.invoke(profile, root / (profile + "-again"))
                    self.assertEqual(rerun.returncode, 0, rerun.stderr)
                    another = json.loads(rerun.stdout)
                    self.assertEqual(another["sha256"], report["sha256"])
                    self.assertEqual(Path(another["provenance"]).read_bytes(), raw)

                    for change in (
                        lambda obj: obj.update(profile="operator"),
                        lambda obj: obj["build"].update(features=["economy"]),
                        lambda obj: obj["components"][0].update(version="2.0.0"),
                        lambda obj: obj["archive"]["members"][0].update(sha256="0" * 64),
                    ):
                        tampered = json.loads(raw)
                        change(tampered)
                        incorrect = module["encode_provenance"](tampered)
                        provenance.write_bytes(incorrect)
                        audit = subprocess.run(
                            [sys.executable, SCRIPT, "inspect", archive, "--expect", profile, "--with-provenance"],
                            cwd=root, capture_output=True, timeout=8,
                        )
                        self.assertNotEqual(audit.returncode, 0)
                        self.assertFalse(audit.stdout)
                        self.assertIn(b"provenance does not match", audit.stderr)
                        self.assertEqual(provenance.read_bytes(), incorrect)
                    provenance.write_bytes(raw)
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

                    # check_products inspects the stage before the separate
                    # report is generated, so reproduce that phase here.
                    provenance.unlink()
                    module["check_products"](
                        module["SELECTIONS"][profile], destination,
                        report["target"], {"archive": archive.name, "sha256": actual},
                    )
                    unexpected = destination / "not-from-the-packager"
                    unexpected.write_bytes(b"keep")
                    with self.assertRaisesRegex(ValueError, "unexpected output"):
                        module["check_products"](
                            module["SELECTIONS"][profile], destination,
                            report["target"], {"archive": archive.name, "sha256": actual},
                        )
                    self.assertEqual(unexpected.read_bytes(), b"keep")
                    unexpected.unlink()
                    provenance.write_bytes(raw)
            self.assertEqual({path.name for path in root.iterdir()}, {
                "core", "core-again", "gameplay", "gameplay-again", "social", "social-again",
            })


if __name__ == "__main__":
    unittest.main()
