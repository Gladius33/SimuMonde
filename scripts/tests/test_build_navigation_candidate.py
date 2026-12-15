"""Public refusal checks and an opt-in exact native candidate build/rebuild."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "scripts/build-native-historical-navigation-candidate.py"


def run(revision, output, *extra):
    return subprocess.run([sys.executable, "-B", SCRIPT, "--expect-revision", revision,
                           "--output", output, *extra],
                          cwd=ROOT, capture_output=True, check=False, timeout=330)


@unittest.skipUnless(sys.platform.startswith("linux"), "Linux candidate")
class NavigationCandidate(unittest.TestCase):
    def test_bad_revision_target_and_occupied_destination_leave_no_output(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            absent = folder / "absent"
            occupied = folder / "occupied"
            occupied.mkdir()
            marker = occupied / "keep"
            marker.write_bytes(b"untouched")
            for revision, destination, extra, reason in (
                ("abc", absent, [], b"full trusted Git SHA"),
                ("0" * 40, absent, ["--expect-target", "aarch64-unknown-linux-gnu"], b"Linux x86_64"),
                ("0" * 40, absent, [], b"does not match local checkout"),
                ("0" * 40, occupied, [], b"output must not exist"),
            ):
                check = run(revision, destination, *extra)
                self.assertEqual((check.returncode, check.stdout), (2, b""))
                self.assertIn(reason, check.stderr)
                self.assertFalse(absent.exists())
                self.assertEqual(marker.read_bytes(), b"untouched")
            self.assertEqual(list(folder.iterdir()), [occupied])

    @unittest.skipUnless(os.environ.get("SIMUMONDE_VERIFY_NAVIGATION_CANDIDATE") == "1",
                         "explicit opt-in for two native offline builds")
    def test_two_offline_builds_match_with_spaces_in_output_parent(self):
        revision = subprocess.check_output(
            ["git", "rev-parse", "HEAD"], cwd=ROOT, text=True, timeout=10).strip()
        with tempfile.TemporaryDirectory(prefix="navigation candidates ") as work:
            folder = Path(work)
            manifests = []
            bytes_by_build = []
            for name in ("first candidate", "second candidate"):
                image = folder / name
                check = run(revision, image)
                self.assertEqual(check.returncode, 0, check.stderr)
                proof = json.loads(check.stdout)
                self.assertEqual(proof, json.loads((image / "candidate.json").read_bytes()))
                manifests.append(proof)
                bytes_by_build.append({p.name: p.read_bytes() for p in image.iterdir()})
            self.assertEqual(manifests[0], manifests[1])
            self.assertEqual(bytes_by_build[0], bytes_by_build[1])
            proof = manifests[0]
            self.assertEqual(proof["revision"], revision)
            self.assertEqual(proof["packages"], ["simumonde-agents", "simumonde-core"])
            self.assertTrue(proof["local_verification"]["exact_pair_continuation"])
            self.assertTrue(proof["local_verification"]["verified_installed_atomic_dual_venue_frontier"])
            self.assertFalse(proof["full_world_import"])
            self.assertFalse(proof["distribution_signed"])
