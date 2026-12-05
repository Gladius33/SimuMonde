#!/usr/bin/env python3
"""Exercise offline verification with an independent, hand-reduced paired trace."""
import runpy
import unittest
from pathlib import Path

check = runpy.run_path(str(Path(__file__).with_name("p01-study.py")))["result_body"]

REQUEST = (b"simumonde-fictional-experiment-v1\nprofile\tfemale\t43\t1.68\t65\n"
           b"model\tfibrosis-process-restore-audit-v1\nparameter\tinitial-fibrosis\t0.3\n"
           b"parameter\tsupport-ms\t1000\nparameter\tcheckpoint-ms\t2000\n"
           b"sample-ms\t0\nsample-ms\t1000\nsample-ms\t2000\nsample-ms\t3000\n")

TRACE = b"""simumonde-api-fibrosis-process-restore-v1	pulse-4.4.0	5e29e5b	0.3	1000	2000	20	clinical-use-unsupported
checkpoint	2000	100	private-native-process-pipe
comparison	continuous-versus-restored	no-tolerance-or-equivalence-assumed
difference	native-clock	s	0	-
difference	oxygen-saturation	fraction	0	-
difference	arterial-oxygen-partial-pressure	mmHg	0	-
difference	venous-oxygen-partial-pressure	mmHg	0	-
difference	arterial-carbon-dioxide-partial-pressure	mmHg	0	-
difference	cardiac-output	L/min	0.125	3000
difference	pulmonary-ventilation	L/min	0	-
observation	continuous	2000	2	0.95	71	39	40	5	9
observation	restored	2000	2	0.95	71	39	40	5	9
observation	continuous	3000	3	0.95	71	39	40	5	9
observation	restored	3000	3	0.95	71	39	40	5.125	9
"""


class ProcessReceipt(unittest.TestCase):
    def test_exact_paired_math_and_no_native_payload(self):
        self.assertEqual(check(TRACE, REQUEST), TRACE)
        for bad in (
            TRACE.replace(b"0.125\t3000", b"0.25\t3000"),
            TRACE.replace(b"0.125\t3000", b"0.125\t2000"),
            TRACE.replace(b"restored\t3000\t3\t", b"restored\t3000\t3.01\t"),
            TRACE.replace(b"private-native-process-pipe", b"exact-and-portable"),
            TRACE.replace(b"checkpoint\t2000\t100", b"checkpoint\t2000\t8388609"),
            TRACE + b"state-payload\t0192\n",
        ):
            with self.assertRaises(ValueError):
                check(bad, REQUEST)
        with self.assertRaises(ValueError):
            check(TRACE, REQUEST.replace(b"sample-ms\t2000", b"sample-ms\t2100"))


if __name__ == "__main__":
    unittest.main()
