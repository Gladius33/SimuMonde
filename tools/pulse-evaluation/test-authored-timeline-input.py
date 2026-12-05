#!/usr/bin/env python3
"""Independent offline admission tests for authored fictional scenarios."""
import unittest
from study_inputs import TIMELINE_RESULT, study_result_schema, timeline_request

CASE = (b"simumonde-fictional-native-timeline-v1\nprofile\tfemale\t43\t1.68\t65\n"
        b"initial-fibrosis\t0.3\ncommand\t1000\texercise-level\t0.23\n"
        b"command\t2000\tshunt-model-coefficient\t0.2\nsample-ms\t0\n"
        b"sample-ms\t1000\nsample-ms\t2000\nsample-ms\t3000\n")


class TimelineInput(unittest.TestCase):
    def test_authored_offline_request_requires_aligned_defined_controls(self):
        coefficient, commands, grid = timeline_request(CASE)
        self.assertEqual(study_result_schema(CASE), TIMELINE_RESULT)
        self.assertEqual((coefficient, commands, grid),
                         (0.3, [(1000,b"exercise-level",0.23),(2000,b"shunt-model-coefficient",0.2)], [0,1000,2000,3000]))
        for bad in (
            CASE.replace(b"shunt-model-coefficient\t0.2", b"fixed-virtual-support\t2"),
            CASE.replace(b"exercise-level", b"unknown-medication"),
            CASE.replace(b"command\t1000", b"command\t1050"),
            CASE.replace(b"0.23", b"-0.0"),
            CASE.replace(b"0.23", b"0.2_3"),
            CASE.replace(b"sample-ms\t3000\n", b""),
        ):
            with self.assertRaises(ValueError):
                study_result_schema(bad)


if __name__ == "__main__":
    unittest.main()
