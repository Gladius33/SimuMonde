#!/usr/bin/env python3
"""Verify benchmark aggregation does not silently mix receipts or accounting."""
from pathlib import Path
import runpy
import unittest

bench = runpy.run_path(str(Path(__file__).with_name("benchmark-native-studies.py")))


class BenchmarkSummary(unittest.TestCase):
    def test_only_exact_result_samples_are_reduced(self):
        h = "a"*64
        sample = {"schema": bench["SAMPLE_KEY"], "wall_ns": 10, "child_cpu_user_s": 0.1,
                  "child_cpu_system_s": 0.2, "largest_waited_process_rss_kib": 100, "result_sha256": h}
        good = bench["summarize"]([sample, sample | {"wall_ns": 30}], h)
        self.assertEqual(good["wall_ns"], {"min": 10, "median": 20, "max": 30})
        for bad in ({"result_sha256": "b"*64}, {"largest_waited_process_rss_kib": 0},
                    {"child_cpu_user_s": float("inf")}, {"wall_ns": True}, {"extra": 0}):
            with self.assertRaises(ValueError):
                bench["summarize"]([sample | bad, sample], h)


if __name__ == "__main__":
    unittest.main()
