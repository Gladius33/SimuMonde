#!/usr/bin/env python3
"""Check offline causal binding to authored commands without measuring efficacy."""
from pathlib import Path
import runpy
import unittest

here = Path(__file__).parent
check = runpy.run_path(str(here/"p01-study.py"))["result_body"]
request = runpy.run_path(str(here/"test-authored-timeline-input.py"))["CASE"]
trace = b"""simumonde-api-fictional-native-timeline-v1	pulse-4.4.0	5e29e5b	0.3	20	2	sample-before-command	clinical-use-unsupported
reference	independent-native-no-command
comparison	mixed-program-not-isolated-effect
columns	oxygen-saturation:fraction	arterial-oxygen-partial-pressure:mmHg	venous-oxygen-partial-pressure:mmHg	arterial-carbon-dioxide-partial-pressure:mmHg	cardiac-output:L/min	pulmonary-ventilation:L/min	commanded-exercise:fraction	realized-work-rate:fraction-of-model-max	achieved-exercise:optional-fraction-of-command	metabolic-power:W
observation	reference	0	0	0.96	70	40	42	5	8	0	0	-	90
observation	reference	1000	1	0.96	70	40	42	5	8	0	0	-	90
command	reference	1000	exercise-level	0.23	reference-no-action
observation	reference	2000	2	0.96	70	40	42	5	8	0	0	-	90
command	reference	2000	shunt-model-coefficient	0.2	reference-no-action
observation	reference	3000	3	0.96	70	40	42	5	8	0	0	-	90
observation	commanded	0	0	0.96	70	40	42	5	8	0	0	-	90
observation	commanded	1000	1	0.96	70	40	42	5	8	0	0	-	90
command	commanded	1000	exercise-level	0.23	accepted-by-model
observation	commanded	2000	2	0.95	70	40	42	5	8	0.23	0.23	1	190
command	commanded	2000	shunt-model-coefficient	0.2	accepted-by-model
observation	commanded	3000	3	0.95	70	40	42	5	8	0.23	0.23	1	190
"""


class TimelineReceipt(unittest.TestCase):
    def test_authored_timeline_receipt_rejects_reordered_commands_and_invented_scope(self):
        self.assertEqual(check(trace, request), trace)
        for bad in (
            trace.replace(b"commanded\t2000\tshunt-model-coefficient\t0.2", b"commanded\t2000\tshunt-model-coefficient\t0.21"),
            trace.replace(b"commanded\t1000\t1\t0.96", b"commanded\t1000\t1\t0.94"),
            trace.replace(b"reference-no-action", b"accepted-by-model"),
            trace.replace(b"sample-before-command", b"sample-after-command"),
            trace.replace(b"mixed-program-not-isolated-effect", b"validated-effect"),
            trace.replace(b"0.23\t0.23\t1\t190", b"0\t0.23\t-\t190"),
        ):
            self.assertNotEqual(bad, trace)
            with self.assertRaises(ValueError):
                check(bad, request)


if __name__ == "__main__":
    unittest.main()
