from pathlib import Path
import tempfile
import unittest

from study_inputs import batch_request, compose_batch
from test_cardio_receipt import HELPERS, IDS, REQUEST, canonical, reply

batch_receipt = HELPERS["batch_receipt"]
read_batch = HELPERS["read_batch_receipt"]


class BatchReceiptTest(unittest.TestCase):
    def test_batch_checks_all_authored_cases_and_preserves_input_order(self):
        second = REQUEST.replace(b"profile\tfemale\t43\t1.68\t65",b"profile\tmale\t39\t1.76\t72")
        cases = [("later",REQUEST),("earlier",second)]
        spec = compose_batch(cases)
        self.assertEqual(batch_request(spec),cases)
        for malformed in ([cases[0],cases[0]], [cases[0],("invalid",second.replace(b"observe\tcardiac-output",b"observe\tclinical-risk"))],
                          [("path/other",REQUEST),cases[1]]):
            with self.assertRaises(ValueError):
                compose_batch(malformed)
        self.assertRaises(ValueError, batch_receipt, spec, [reply(REQUEST)], IDS)

    def test_batch_refuses_reordered_or_mixed_provider_receipts(self):
        spec = compose_batch([("sample-a",REQUEST),("sample-b",REQUEST)])
        value = batch_receipt(spec,[reply(REQUEST)]*2,IDS)
        with tempfile.TemporaryDirectory() as work:
            leaf = Path(work)/"receipt.json"
            leaf.write_bytes(canonical(value))
            original, ids, parsed = read_batch(leaf)
            self.assertEqual((original,ids),(spec,IDS))
            self.assertEqual([x[0] for x in parsed],["sample-a","sample-b"])
            value["cases"].reverse()
            leaf.write_bytes(canonical(value))
            with self.assertRaises(ValueError):
                read_batch(leaf)
            value["cases"].reverse()
            value["cases"][1]["study"]["identity"] = dict(IDS,pulse_probe_sha256="4"*64)
            leaf.write_bytes(canonical(value))
            with self.assertRaises(ValueError):
                read_batch(leaf)


    def test_batch_export_preserves_uncut_signed_values_and_refuses_missing_projection(self):
        spec = compose_batch([("sample-a",REQUEST),("sample-b",REQUEST)])
        val = batch_receipt(spec,[reply(REQUEST)]*2,IDS)
        with tempfile.TemporaryDirectory() as work:
            leaf = Path(work)/"receipt.json"
            leaf.write_bytes(canonical(val))
            spec,_,items = read_batch(leaf)
            out,n = HELPERS["export_batch"](spec,items,["sample-b"],["native-glomerular-net-path-flow"])
            self.assertEqual(n,30)
            rows = [line.split(b"\t") for line in out.splitlines() if line.startswith(b"value\t")]
            self.assertTrue(all(x[1]==b"sample-b" and x[4]==b"native-glomerular-net-path-flow"
                                and x[-1]==b"signed-native-path-diagnostic" for x in rows))
            self.assertEqual(rows[0][7:9],[b"-1",b"native-model-output"])
            self.assertEqual(rows[4][7:9],[b"0",b"within-model-interaction"])
            for names,signals in ((["unknown"],None), (None,["oxygen-saturation"]), (None,["cardiac-output"]*2)):
                with self.assertRaises(ValueError):
                    HELPERS["export_batch"](spec,items,names,signals)


    def test_timing_contrast_rejects_mismatched_profiles_and_nonreproducing_controls(self):
        a = REQUEST.replace(b"cardio-renal-pulmonary-v1",b"cardio-renal-preset-v1").replace(
            b"observe\tcardiac-output",b"parameter\tvirtual-preset-ms\t2000\nobserve\tcardiac-output").replace(
            b"sample-ms\t4000\n",b"sample-ms\t3000\nsample-ms\t4000\n")
        b = a.replace(b"virtual-preset-ms\t2000",b"virtual-preset-ms\t3000")
        spec = compose_batch([("early",a),("late",b)])
        left,right = reply(a,preset=True),reply(b,preset=True)
        out,n = HELPERS["contrast_batch"](spec,[("early",a,left),("late",b,right)],"early","late")
        self.assertEqual(n,70)
        self.assertIn(b"paired-cases\tearly\tlate\t2000\t3000",out)
        with self.assertRaises(ValueError):
            HELPERS["contrast_batch"](spec,[("early",a,left),("late",b,right)],"late","early")
        changed = right.replace(b"observed\t4500\tcardiac-output\tL/min\t5\t5\t5\t5\t0",
                                b"observed\t4500\tcardiac-output\tL/min\t6\t6\t5\t5\t0")
        with self.assertRaisesRegex(ValueError,"no-preset controls"):
            HELPERS["contrast_batch"](spec,[("early",a,left),("late",b,changed)],"early","late")
        different = b.replace(b"profile\tfemale\t43",b"profile\tfemale\t44")
        mixed = compose_batch([("early",a),("late",different)])
        with self.assertRaisesRegex(ValueError,"one profile"):
            HELPERS["contrast_batch"](mixed,[("early",a,left),("late",different,right)],"early","late")


if __name__ == "__main__":
    unittest.main()
