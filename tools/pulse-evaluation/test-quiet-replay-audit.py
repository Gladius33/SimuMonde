#!/usr/bin/env python3
"""Check bounded diagnostic grammar and exact-f64 comparison without any solver."""
from pathlib import Path
import runpy
import unittest

tool=runpy.run_path(str(Path(__file__).with_name("verify-quiet-replay-audit.py")))
compare=tool["compare"]
inspect=tool["parse_snapshotless"]
parse_grid=tool["parse_grid"]
GRID=(0,10000,120000)
CUT=10000

def lines(*parts): return ("\n".join(parts)+"\n").encode()
def ordinary(grid=GRID):
    return lines("simumonde-native-quiet-respiratory-grid-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\tposture-unspecified\tnative-derived-ventilation\t3",
                 *(f"observation\t{at}\t{1+at//1000}\t12\t500\t6" for at in grid),
                 f"complete\t{grid[-1]}")
def sample(label, at, delta=-0., cardiac=5.):
    return f"{label}\t{at}\t{1+at//1000}\t12\t500\t6\t70\t{cardiac}\t70\t72\t1\t1\t95\t{delta}"
def native(encoding, changed=5.):
    cut=CUT if encoding!="none" else 0
    H=f"simumonde-native-quiet-replay-audit-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\t{encoding}\t{cut}\tsame-process-fresh-engine\tposture-unspecified\tclinical-use-unsupported"
    body=[H,sample("observation",0),sample("observation",10000)]
    if cut:
        body.extend(("checkpoint\t10000\t125000",sample("restored",10000)))
    body.append(sample("observation",120000))
    if cut:
        body.append(sample("restored",120000,delta=0.,cardiac=changed))
    body.append("complete\t120000")
    return lines(*body)

class QuietAuditTests(unittest.TestCase):
    def setUp(self):
        self.plain=parse_grid(ordinary(),GRID)
        self.snapshotless=inspect(native("none"),GRID,self.plain)

    def test_quiet_replay_audit_keeps_signed_zero_and_distinguishes_drift(self):
        diag=compare(native("json",5.0000001),GRID,CUT,"json",self.snapshotless)
        self.assertEqual(diag["restored_sample_count"],2)
        self.assertFalse(diag["all_reported_values_exact"])
        diff=diag["signals"]["cardiac-output-l-per-min"]
        self.assertEqual((diff["mismatching_samples"],diff["first_offset_ms"]),(1,120000))
        self.assertAlmostEqual(diff["maximum_absolute_delta"],1e-7)
        signed=diag["signals"]["mean-arterial-oxygen-delta-mmHg"]
        self.assertEqual((signed["mismatching_samples"],signed["maximum_absolute_delta"]),(1,0.))

    def test_quiet_replay_audit_rejects_drift_in_uninterrupted_reference(self):
        bad=native("binary").replace(sample("observation",120000).encode(),sample("observation",120000,cardiac=6).encode())
        with self.assertRaisesRegex(ValueError,"changed the uninterrupted trajectory"):
            compare(bad,GRID,CUT,"binary",self.snapshotless)
        bad_plain=ordinary().replace(b"observation\t120000\t121\t12",b"observation\t120000\t121\t13")
        with self.assertRaisesRegex(ValueError,"differs from normal quiet samples"):
            inspect(native("none"),GRID,parse_grid(bad_plain,GRID))

    def test_quiet_replay_audit_rejects_fake_checkpoint_scope_and_partial_results(self):
        body=native("binary")
        for changed in (
            body.replace(b"checkpoint\t10000\t125000",b"checkpoint\t10000\t9000000"),
            body.replace(b"clinical-use-unsupported",b"clinical-use"),
            body.replace(b"complete\t120000\n",b""),
            body.replace(b"restored\t120000\t121",b"restored\t120000\t119"),
            body.replace(b"restored\t120000\t121\t12",b"restored\t120000\t121\tNaN"),
        ):
            self.assertNotEqual(body,changed)
            with self.assertRaises(ValueError):
                compare(changed,GRID,CUT,"binary",self.snapshotless)

if __name__=="__main__":
    unittest.main()
