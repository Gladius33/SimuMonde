import unittest
from renal_path_decomposition import decompose,parse


class PathAudit(unittest.TestCase):
    def trace(self):
        rows=["simumonde-native-renal-path-decomposition-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\t0.2\t0.1\t0.1\t100\t200\t0.12\t20\t16\tsample-before-exercise-command"]
        for i in range(16):
            t=i*20
            rows.append(f"path-tick\t{t}\t{1+t/1000}\t{int(t in (20,100,200))}\t1\t-2\t-1")
            if t in (100,200):
                rows.append(f"exercise\t{t}\t{0.12 if t==100 else 0}\taccepted-by-model")
        rows.extend(("complete\t300\tsample-before-exercise-command",""))
        return "\n".join(rows).encode()

    def test_signed_native_path_cancellation_never_becomes_mass_transport(self):
        result=decompose(parse(self.trace()))
        self.assertEqual(result["closed_cycles"],2)
        self.assertEqual(result["sample_count"],16)
        self.assertEqual(result["nonpositive_sum_with_forward_side_ticks"],9)
        self.assertEqual(result["opposing_direction_ticks"],9)
        self.assertFalse(result["mass_transport_inferred"])
        last=result["cycles"][-1]
        self.assertAlmostEqual(last["signed_native_integral_ml"],-.1)
        self.assertAlmostEqual(last["forward_side_only_integral_ml"],.1)
        self.assertAlmostEqual(last["reverse_side_magnitude_integral_ml"],.2)

    def test_signed_native_path_refuses_false_totals_even_outside_closed_cycles(self):
        with self.assertRaises(ValueError):
            decompose(parse(self.trace().replace(b"1\t-2\t-1\n",b"1\t-2\t0\n",1)))


if __name__=="__main__":
    unittest.main()
