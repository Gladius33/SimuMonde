import unittest
from oxygen_cycle_matrix import SCHEMA,parse_matrix

A=b"case\tcase-01\tfemale\t43\t1.68\t65\t0.3\t1000\t10000\t0\t1000\t10000\t10100\t11000"
B=b"case\tcase-02\tmale\t39\t1.76\t72\t0.25\t2000\t20000\t0\t2000\t20000\t20100\t22000"

def plan(a=A,b=B):
    return b"\n".join((SCHEMA,a,b,b""))

class Matrix(unittest.TestCase):
    def test_native_snapshot_matrix_admits_distinct_bounded_fictional_inputs(self):
        a,b=parse_matrix(plan())
        self.assertEqual(a.case_id,"case-01")
        self.assertEqual(b.native[-1],(0,2000,20000,20100,22000))
        self.assertEqual(a.native[2:4],(1000,10000))

    def test_native_snapshot_matrix_rejects_unsampled_cuts_and_unknown_fields(self):
        for invalid in (plan(A.replace(b"10000\t0",b"9000\t0")),plan(A.replace(b"1.68",b"inf")),
                        plan(B.replace(b"case-02",b"case-01"),B),plan()+b"diagnosis\tx\n",
                        plan(A.replace(b"10100",b"10101")),plan(A.replace(b"case-01",b"personal-label"))):
            with self.subTest(invalid=invalid),self.assertRaises(ValueError):
                parse_matrix(invalid)

if __name__=="__main__":
    unittest.main()
