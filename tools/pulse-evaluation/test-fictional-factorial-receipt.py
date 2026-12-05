import unittest
from study_inputs import FACTORIAL_RESULT, factorial_request, study_result_schema

DOC = (b"simumonde-fictional-native-factorial-v1\nprofile\tfemale\t43\t1.68\t65\n"
       b"initial-fibrosis\t0.3\ncommand\t1000\texercise-level\t0.23\n"
       b"command\t4000\tfixed-virtual-support\t-\n"
       b"sample-ms\t0\nsample-ms\t1000\nsample-ms\t2000\nsample-ms\t4000\nsample-ms\t5000\nsample-ms\t6000\n")


class FactorialReceipt(unittest.TestCase):
    def test_factorial_offline_request_requires_the_same_sampled_fictional_controls(self):
        self.assertEqual(study_result_schema(DOC),FACTORIAL_RESULT)
        self.assertEqual(factorial_request(DOC),(.3,1000,.23,4000,[0,1000,2000,4000,5000,6000]))
        for bad in (
            DOC.replace(b"fixed-virtual-support\t-",b"treatment\t-"),
            DOC.replace(b"fixed-virtual-support\t-",b"fixed-virtual-support\t1"),
            DOC.replace(b"sample-ms\t2000\n",b""),
            DOC.replace(b"sample-ms\t5000\n",b""),
            DOC.replace(b"exercise-level\t0.23",b"exercise-level\t0"),
        ):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                study_result_schema(bad)


if __name__=="__main__":
    unittest.main()
