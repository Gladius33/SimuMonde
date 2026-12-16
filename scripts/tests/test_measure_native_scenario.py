"""Exercise the actual offline core benchmark without a performance threshold."""
import json
from pathlib import Path
import shutil
import subprocess
import sys
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "measure-native-scenario.py"


def run(*options):
    return subprocess.run([sys.executable, SCRIPT, *options], capture_output=True, timeout=180)


@unittest.skipUnless(sys.platform == "linux", "benchmark accounting is Linux-specific")
class NativeScenarioMeasurement(unittest.TestCase):
    def test_bounds_reject_before_starting_a_build(self):
        for args in [
            ("--intervals", "4", "--chunk", "4"),
            ("--intervals", "16", "16"),
            ("--intervals", "16", "32", "--handoff-at", "16"),
            ("--intervals", "16", "--handoff-at", "0"),
            ("--intervals", "1024", "1023", "--chunk", "1", "--repeats", "15"),
        ]:
            with self.subTest(args=args):
                result = run(*args)
                self.assertNotEqual(result.returncode, 0, result.stdout)
                self.assertFalse(result.stdout)
                self.assertNotIn(b"Compiling", result.stderr)

    def _need_rust(self):
        if not shutil.which("rustup"):
            self.skipTest("needs the pinned toolchain already installed")
        toolchain = subprocess.run(
            ["rustup", "run", "1.100.1", "rustc", "-V"], capture_output=True, timeout=10,
        )
        if toolchain.returncode:
            self.skipTest("preinstall Rust 1.100.1 for the offline acceptance")

    def test_native_handoff_preserves_fractional_debt_and_replays_prefix_receipt(self):
        self._need_rust()
        result = run("--intervals", "16", "--chunk", "4", "--repeats", "1", "--handoff-at", "5")
        self.assertEqual(result.returncode, 0, result.stderr)
        report = json.loads(result.stdout)
        self.assertEqual(report["workload"]["handoff_at"], 5)
        row, = report["results"]
        self.assertEqual((row["expected_ticks"], row["expected_debt_ms"]), (24, 0))
        self.assertTrue(row["baseline_byte_identical"])
        sample, = row["samples"]
        self.assertEqual(sample["split"]["advances"]["processes"], 5)
        self.assertEqual(sample["baseline"]["advances"]["processes"], 1)
        self.assertNotIn("handoff", sample["baseline"])
        handoff = sample["split"]["handoff"]
        self.assertEqual(
            (handoff["prefix_intervals"], handoff["prefix_tick"], handoff["prefix_debt_ms"]),
            (5, 6, 21),
        )
        self.assertLess(handoff["prefix_bytes"], row["checkpoint_bytes"])
        self.assertRegex(handoff["prefix_sha256"], r"^[a-f0-9]{64}$")
        self.assertNotEqual(handoff["prefix_sha256"], row["checkpoint_sha256"])
        self.assertIs(handoff["exact_unchanged_retry"], True)
        self.assertIs(handoff["source_unchanged_after_resume"], True)
        for phase in (handoff["fork"], handoff["receipt_retry"]):
            self.assertGreater(phase["peak_rss_kib"], 0)
            self.assertGreaterEqual(phase["cpu_ms"], 0)
            self.assertGreater(phase["wall_ms"], 0)

    def test_real_build_split_restart_and_baseline_have_exact_state_and_receipts(self):
        self._need_rust()
        result = run("--intervals", "16", "--chunk", "4", "--repeats", "1")
        self.assertEqual(result.returncode, 0, result.stderr)
        report = json.loads(result.stdout)
        self.assertIn("1.100.1", report["build"]["rustc"])
        self.assertIn("--offline", report["build"]["command"])
        self.assertIn("--no-default-features", report["build"]["command"])
        self.assertEqual(report["machine"]["system"], "Linux")
        self.assertEqual(report["workload"]["discarded_warmups_per_size"], 1)
        self.assertIsNone(report["workload"]["handoff_at"])
        row, = report["results"]
        self.assertEqual(row["expected_ticks"], 24)
        self.assertEqual(row["expected_debt_ms"], 0)
        self.assertTrue(row["baseline_byte_identical"])
        self.assertRegex(row["checkpoint_sha256"], r"^[a-f0-9]{64}$")
        self.assertGreater(row["checkpoint_bytes"], 0)
        sample, = row["samples"]
        self.assertEqual(sample["split"]["advances"]["processes"], 4)
        self.assertEqual(sample["baseline"]["advances"]["processes"], 1)
        for phase in (sample["split"]["init"], sample["split"]["advances"],
                      sample["baseline"]["advances"], sample["verify_exact"]):
            self.assertGreater(phase["peak_rss_kib"], 0)
            self.assertGreaterEqual(phase["cpu_ms"], 0)
            self.assertGreater(phase["wall_ms"], 0)
