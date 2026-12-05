#!/usr/bin/env python3
"""Check offline rhythm readback structure without imposing an outcome."""
import runpy
import unittest
from pathlib import Path

check = runpy.run_path(str(Path(__file__).with_name("p01-study.py")))["result_body"]

REQUEST = (b"simumonde-fictional-experiment-v1\nprofile\tfemale\t43\t1.68\t65\n"
           b"model\tsinus-rhythm-transition-v1\nparameter\tonset-ms\t30000\n"
           b"parameter\treset-ms\t150000\nsample-ms\t0\nsample-ms\t30000\n"
           b"sample-ms\t150000\nsample-ms\t390000\n")
TRACE = b"""simumonde-api-sinus-rhythm-transition-v1	pulse-4.4.0	5e29e5b	30000	150000	20	sample-before-action	clinical-use-unsupported
commands	30000	sinus-tachycardia	150000	normal-sinus	no-ecg-or-treatment
columns	oxygen-saturation:fraction	heart-rate:1/min	mean-arterial-pressure:mmHg	cardiac-output:L/min	central-venous-pressure:mmHg	stroke-volume:mL	reported-rhythm:model-category
observation	reference	0	0	0.96	70	90	5	5	70	normal-sinus
observation	reference	30000	30	0.96	70	90	5	5	70	normal-sinus
observation	reference	150000	150	0.96	70	90	5	5	70	normal-sinus
observation	reference	390000	390	0.96	70	90	5	5	70	normal-sinus
observation	transition	0	0	0.96	70	90	5	5	70	normal-sinus
observation	transition	30000	30	0.96	70	90	5	5	70	normal-sinus
observation	transition	150000	150	0.96	130	90	5	5	70	sinus-tachycardia
observation	transition	390000	390	0.96	70	90	5	5	70	normal-sinus
"""


class RhythmReceipt(unittest.TestCase):
    def test_does_not_infer_category_from_command_or_rate(self):
        self.assertEqual(check(TRACE, REQUEST), TRACE)
        # Recomputed exact-run comparison detects altered bytes; structural
        # validation does not infer a rhythm from a rate or command.
        alternative = TRACE.replace(b"5\t5\t70\tsinus-tachycardia\n", b"5\t5\t70\tother-model-category\n")
        self.assertEqual(check(alternative, REQUEST), alternative)
        for bad in (
            TRACE.replace(b"no-ecg-or-treatment", b"claims-treatment"),
            TRACE.replace(b"normal-sinus\tno-ecg-or-treatment", b"sinus-tachycardia\tno-ecg-or-treatment"),
            TRACE.replace(b"rate:1/min", b"rate:Hz"),
            TRACE.replace(b"transition\t30000\t30\t0.96\t70", b"transition\t30000\t30\t0.96\t71"),
            TRACE.replace(b"transition\t150000\t150", b"transition\t150000\t151"),
            TRACE.replace(b"70\tsinus-tachycardia\n", b"70\tunsupported-label\n"),
        ):
            self.assertNotEqual(bad, TRACE)
            with self.assertRaises(ValueError):
                check(bad, REQUEST)


if __name__ == "__main__":
    unittest.main()
