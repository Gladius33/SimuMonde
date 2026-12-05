import unittest
from renal_cycle_diagnostics import parse,reduce


class RenalDiagnostic(unittest.TestCase):
    def trace(self):
        rows=["simumonde-native-cardio-renal-cycle-audit-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\t0.2\t0.1\t0.1\t100\t200\t0.12\t20\t16\tsample-before-exercise-command"]
        for i in range(16):
            t=i*20
            rows.append(f"tick\t{t}\t{1+t/1000}\t{int(t in (20,100,200))}\t{-5 if t<200 else 7}\t{3 if t<200 else -4}")
            if t in (100,200):
                rows.append(f"exercise\t{t}\t{0.12 if t==100 else 0}\taccepted-by-model")
        rows.extend(("complete\t300\tsample-before-exercise-command",""))
        return "\n".join(rows).encode()

    def test_signed_renal_cycle_integral_excludes_unfinished_fragments_and_next_edge(self):
        result=reduce(parse(self.trace()))
        self.assertEqual(result["observed_closed_cycles"],2)
        self.assertEqual(result["excluded_initial_tail_ticks"],1)
        self.assertEqual(result["excluded_terminal_tail_ticks"],6)
        self.assertEqual(result["cycle_counts_with_negative_mean"],[2,0])
        last=result["cycles"][-1]
        self.assertEqual(last["phase"],"exercise")
        self.assertEqual(last["signed_diagnostic_means_ml_min"],[-5.,3.])
        self.assertAlmostEqual(last["left_hold_integrals_ml"][0],-5*100/60000)
        self.assertFalse(result["kidney_function_inferred"])

    def test_signed_renal_cycle_requires_every_tick_and_both_action_receipts(self):
        base=self.trace()
        for bad in (base.replace(b"tick\t40\t",b"tick\t41\t"),base.replace(b"exercise\t200\t0",b"exercise\t200\t0.1"),
                    base.replace(b"tick\t20\t1.02\t1",b"tick\t20\t1.02\t2")):
            with self.assertRaises(ValueError):
                parse(bad)


if __name__=="__main__":
    unittest.main()
