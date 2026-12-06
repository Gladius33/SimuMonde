#!/usr/bin/env python3
"""A complete three-arm support window can only gain observations."""
from pathlib import Path
import runpy
import unittest

from study_inputs import digest
from window_prefix import compare_observed_prefix, compare_pinned_receipts, prepare_extension

P=Path(__file__).parent
case=runpy.run_path(str(P/"test-copd-window-receipt.py"))
SHORT=case["REQUEST"]; LONG=SHORT+b"sample-ms\t7000\n"
BASE=case["result"](); STUDY=case["STUDY"]; IDENTITY=case["IDENTITY"]
ARMS=case["COPD_WINDOW_ARMS"]


def longer_trace():
    out=[]
    for row in BASE.splitlines():
        out.append(row)
        cols=row.split(b"\t")
        if cols[:1]==[b"observation"] and cols[2]==b"6000":
            out.append(b"\t".join((*cols[:2],b"7000",b"7.0",*cols[4:])))
    return b"\n".join(out)+b"\n"


class WindowPrefix(unittest.TestCase):
    def test_support_prefix_allows_only_append_only_fictional_observations(self):
        for changed in (
            SHORT, LONG.replace(b"female\t43",b"female\t44"),
            LONG.replace(b"event-right\t0.18",b"event-right\t0.19"),
            LONG.replace(b"withdrawal-ms\t4000",b"withdrawal-ms\t5000"),
            LONG.replace(b"sample-ms\t3000\n",b""), LONG+b"sample-ms\t60100\n",
            LONG.replace(b"sample-ms\t6000",b"sample-ms\t06000"),
        ):
            with self.subTest(changed=changed), self.assertRaises(ValueError):
                prepare_extension(SHORT,changed)
        self.assertEqual(compare_observed_prefix(SHORT,BASE,LONG,longer_trace()),
                          {"frontier_ms":6000,"extended_frontier_ms":7000,"matched_arms":3,
                           "matched_rows":21,"matched_signal_values":126,"matched_mode_labels":21,
                           "appended_rows":3})

    def test_support_prefix_refuses_drift_in_each_arm_or_receipt_identity(self):
        later=longer_trace()
        for arm in ARMS:
            sampled=b"observation\t"+arm+b"\t6000\t6.0\t"
            row=next(x for x in later.splitlines() if x.startswith(sampled))
            changed=b"\t".join((*row.split(b"\t")[:4],b"87",*row.split(b"\t")[5:]))
            with self.subTest(arm=arm), self.assertRaisesRegex(ValueError,"prefix changed"):
                compare_observed_prefix(SHORT,BASE,LONG,later.replace(row,changed,1))
        first=case["pack"](SHORT,BASE)
        second=case["pack"](LONG,later)
        compare=lambda a,b,c,d:compare_pinned_receipts(a,b,c,d,STUDY["decode_receipt"])
        proof=compare(first,digest(first),second,digest(second))
        for flag in ("solver_executed","native_state_restored","authenticity_established","clinical_validation"):
            self.assertIs(proof[flag],False)
        other=STUDY["canonical"](STUDY["receipt"](LONG,later,{**IDENTITY,"pulse_probe_sha256":"0"*64}))
        with self.assertRaisesRegex(ValueError,"execution identity"):
            compare(first,digest(first),other,digest(other))
        with self.assertRaisesRegex(ValueError,"operator-supplied digest"):
            compare(first,"0"*64,second,digest(second))


if __name__=="__main__":
    unittest.main()
