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
            ("--intervals", "1024", "1023", "--chunk", "1", "--repeats", "15"),
        ]:
            with self.subTest(args=args):
                result = run(*args)
                self.assertNotEqual(result.returncode, 0, result.stdout)
                self.assertFalse(result.stdout)
                self.assertNotIn(b"Compiling", result.stderr)

    @unittest.skipUnless(shutil.which("rustup"), "needs the pinned toolchain already installed")
    def test_real_build_split_restart_and_baseline_have_exact_state_and_receipts(self):
        toolchain = subprocess.run(
            ["rustup", "run", "1.100.1", "rustc", "-V"], capture_output=True, timeout=10,
        )
        if toolchain.returncode:
            self.skipTest("preinstall Rust 1.100.1 for the offline acceptance")
        result = run("--intervals", "16", "--chunk", "4", "--repeats", "1")
        self.assertEqual(result.returncode, 0, result.stderr)
        report = json.loads(result.stdout)
        self.assertIn("1.100.1", report["build"]["rustc"])
        self.assertIn("--offline", report["build"]["command"])
        self.assertIn("--no-default-features", report["build"]["command"])
        self.assertEqual(report["machine"]["system"], "Linux")
        self.assertEqual(report["workload"]["discarded_warmups_per_size"], 1)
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
