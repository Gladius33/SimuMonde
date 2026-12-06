import importlib.util
from pathlib import Path
import unittest

PATH = Path(__file__).with_name("worker_topp_stdio.py")
spec = importlib.util.spec_from_file_location("worker_topp_stdio", PATH)
WORKER = importlib.util.module_from_spec(spec)
spec.loader.exec_module(WORKER)

LEGACY = (b"simumonde-topp-reference-v1\nclock\ttopp-source-model-day\n"
          b"synthetic-initial\t250\t2.8\t37\nsensitivity-factor\t0.45\n"
          b"compare-after\t7\nsample-model-day\t0\nsample-model-day\t7\nsample-model-day\t30\n")
AUTHORED = LEGACY.replace(b"reference-v1", b"reference-v2").replace(
    b"compare-after\t7\n", b"compare-after\t7\nproduction-ratio\t0.88\nresponse-ratio\t1.22\n")


class AuthoredToppTests(unittest.TestCase):
    def test_topp_native_worker_reuses_authored_ratios_for_reconstruction(self):
        self.assertEqual(WORKER.parse(LEGACY)[-1], (0.7, 1.6))
        self.assertEqual(WORKER.parse(AUTHORED)[-1], (0.88, 1.22))
        heading = (b"simumonde-topp-observed-worker-v1\tfictional-metabolic-subsystem-only"
                   b"\ttopp-source-model-day\t7\tparameter-change-not-applied\n")
        rows = b"".join(
            ("boundary\t"+branch+"\t2.5000000000000000e2\t2.7999999999999998e0\t3.7000000000000000e1\n").encode()
            for branch in WORKER.BRANCHES)
        record = WORKER.parse_reconstruction(heading+rows+AUTHORED)
        self.assertEqual(record[-3:], ((0.88,1.22),7,"parameter-change-not-applied"))

    def test_topp_native_worker_refuses_ambiguous_or_unbounded_authored_controls(self):
        for bad in (AUTHORED.replace(b"1.22",b"1.800001"), AUTHORED.replace(b"response-ratio",b"dose"),
                    AUTHORED.replace(b"production-ratio\t0.88\n",b""),
                    AUTHORED.replace(b"reference-v2",b"reference-v1")):
            with self.assertRaises(ValueError):
                WORKER.parse(bad)
