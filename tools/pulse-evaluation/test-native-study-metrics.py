#!/usr/bin/env python3
"""Check metric identity requirements without a native provider dependency."""
import hashlib
from types import SimpleNamespace
import unittest

from native_study_metrics import summarize


def usage(cpu, system, rss):
    return SimpleNamespace(ru_utime=cpu, ru_stime=system, ru_maxrss=rss)


class NativeMetricTests(unittest.TestCase):
    def test_exact_result_and_fresh_process_required_for_profile(self):
        body = b"fictional observation"
        h = hashlib.sha256(body).hexdigest()
        result = summarize(usage(0,0,0), usage(1.5,.25,10240), 2000000000, h, body)
        self.assertEqual(result["largest_waited_process_rss_kib"], 10240)
        self.assertEqual(result["child_cpu_user_s"], 1.5)
        self.assertEqual(result["result_sha256"], h)
        for before, after, end, expected, raw in (
            (usage(0,0,1), usage(1,.1,10), 10, h, body),
            (usage(2,0,0), usage(1,.1,10), 10, h, body),
            (usage(0,0,0), usage(1,.1,0), 10, h, body),
            (usage(0,0,0), usage(1,.1,10), 0, h, body),
            (usage(0,0,0), usage(1,.1,10), 10, h, body+b"x"),
        ):
            with self.assertRaises(ValueError):
                summarize(before, after, end, expected, raw)


if __name__ == "__main__":
    unittest.main()
