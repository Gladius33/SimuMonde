import unittest

from native_timing_receipt import measure

TRAJECTORY = b"simumonde-native-cardio-renal-preset-v1\tpulse-4.4.0\ncomplete\t8000\tsample-before-exercise-command\n"
FOOTER = b"native-timing\tsteady-clock-ns\t1000\t200\t1400\t8000\t400\n"


class NativeTimingTest(unittest.TestCase):
    def test_native_timing_preserves_original_trajectory_and_wall_breakdown(self):
        got = measure(TRAJECTORY+FOOTER, TRAJECTORY, 8000, 1700)
        self.assertEqual(got["initialization_ns"],1000)
        self.assertEqual(got["other_native_ns"],200)
        self.assertEqual(got["native_steps"],400)

    def test_native_timing_refuses_changed_trace_clock_arithmetic_or_steps(self):
        for changed in (TRAJECTORY + FOOTER.replace(b"\t400",b"\t401"),
                        TRAJECTORY + FOOTER.replace(b"1400",b"1199"),
                        TRAJECTORY + FOOTER.replace(b"1400",b"2000"),
                        TRAJECTORY + FOOTER.replace(b"steady-clock-ns",b"cpu-time"),
                        TRAJECTORY.replace(b"\t8000\t",b"\t7900\t") + FOOTER):
            with self.assertRaises(ValueError):
                measure(changed,TRAJECTORY,8000,1700)


if __name__ == "__main__":
    unittest.main()
