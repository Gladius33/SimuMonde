#!/usr/bin/env python3
"""Reject incomplete or causally reordered private respiratory replay traces."""
import runpy
from pathlib import Path
import unittest

from support_window_audit import ARMS, measured_differences, prepare, read_trace

P = Path(__file__).parent
REQUEST = runpy.run_path(str(P/"test-copd-window-receipt.py"))["REQUEST"]
PLAN = prepare(REQUEST,b"3000")
ARM = ARMS[1]


def fixture():
    rows = [("simumonde-native-copd-private-support-replay-v1","pulse-4.4.0","4.4.0","5e29e5b",
             "event","1000","20",str(len(PLAN.grid)),*PLAN.initial,*PLAN.event_shape,
             "sample-before-exacerbation","2000","4000",ARM,"3000")]
    for t in PLAN.grid:
        mode = ARM if 2000 < t <= 4000 else ARMS[0]
        signals = (str(t/1000),"80","12","400","2")
        rows.extend((("observation",str(t),*signals),("oxygen",str(t),"0.9"),("selection",str(t),mode)))
        if t==3000:
            rows.append(("checkpoint",str(t),"2345"))
        if t>=3000:
            rows.extend((("restored",str(t),*signals),("restored-oxygen",str(t),"0.9"),
                         ("restored-selection",str(t),mode)))
        if t in (1000,2000,4000):
            rows.append({1000:("event","1000","applied"),2000:("support","2000",ARM),
                         4000:("withdraw","4000",ARM)}[t])
    rows.append(("complete","6000","sample-before-exacerbation","selection-observed-start-and-withdrawal"))
    return ("\n".join("\t".join(row) for row in rows)+"\n").encode()


class PrivateWindow(unittest.TestCase):
    def test_support_audit_binds_interior_checkpoint_and_measured_pairs(self):
        for wrong in (b"2000",b"2500",b"4000",b"6000"):
            with self.subTest(wrong=wrong),self.assertRaises(ValueError):
                prepare(REQUEST,wrong)
        live,replay=read_trace(fixture(),PLAN,ARM,"5e29e5b")
        self.assertEqual(len(live),7)
        self.assertEqual(measured_differences(live[3:],replay,PLAN.grid[3:]), {})
        raw=fixture().replace(b"restored\t5000\t5.0\t80",b"restored\t5000\t5.0\t81")
        a,b=read_trace(raw,PLAN,ARM,"5e29e5b")
        self.assertEqual(measured_differences(a[3:],b,PLAN.grid[3:]),
                         {"heart-per-min":{"first_ms":5000,"count":1,"max_abs":1}})

    def test_support_audit_rejects_misordered_and_unbound_native_records(self):
        raw=fixture()
        for before,after in ((b"checkpoint\t3000\t2345",b"checkpoint\t3000\t9000000"),
                             (b"checkpoint\t3000\t2345",b"checkpoint\t4000\t2345"),
                             (b"restored-oxygen\t5000\t0.9",b"restored-oxygen\t5000\tNaN"),
                             (b"restored\t5000\t5.0",b"restored\t5000\t5.0001"),
                             (b"event\t1000\tapplied\n",b"event\t1000\tapplied\nevent\t1000\tapplied\n"),
                             (b"restored-selection\t4000\t"+ARM.encode(),b"restored-selection\t4000\tno-support"),
                             (b"5e29e5b\tevent\t",b"0000000\tevent\t")):
            altered=raw.replace(before,after,1)
            self.assertNotEqual(altered,raw)
            with self.subTest(before=before),self.assertRaises(ValueError):
                read_trace(altered,PLAN,ARM,"5e29e5b")


if __name__ == "__main__":
    unittest.main()
