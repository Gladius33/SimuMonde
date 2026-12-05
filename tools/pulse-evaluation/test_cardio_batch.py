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


if __name__ == "__main__":
    unittest.main()
