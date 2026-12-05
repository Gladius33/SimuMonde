from pathlib import Path
import runpy
import tempfile
import unittest

from receipt_traces import CARDIO_ARMS, CARDIO_COLUMNS
from study_inputs import CARDIO_FIELDS, CARDIO_MODEL, CARDIO_RESULT, NEUTRAL_SCHEMA, cardio_request

HELPERS = runpy.run_path(str(Path(__file__).with_name("p01-study.py")))
result_body, receipt, canonical, read_receipt = (HELPERS[n] for n in
    ("result_body", "receipt", "canonical", "read_receipt"))

REQUEST = (NEUTRAL_SCHEMA + b"\nprofile\tfemale\t43\t1.68\t65\nmodel\t" + CARDIO_MODEL + b"\n"
    b"parameter\tpulmonary-coefficient\t0.21\nparameter\tleft-renal-coefficient\t0.23\n"
    b"parameter\tright-renal-coefficient\t0.19\nparameter\tonset-ms\t1000\n"
    b"parameter\twithdrawal-ms\t4000\nparameter\texercise-level\t0.16\n"
    b"observe\tcardiac-output\nobserve\tnative-glomerular-net-path-flow\n"
    b"sample-ms\t0\nsample-ms\t1000\nsample-ms\t2000\nsample-ms\t4000\nsample-ms\t4500\nsample-ms\t6000\n")
IDS = {"rust_api_sha256": "1"*64, "pulse_probe_sha256": "2"*64, "technical_manifest_sha256": "3"*64}


def reply(raw):
    _, _, _, _, grid, selection = cardio_request(raw)
    signed = b"native-glomerular-net-path-flow"
    selected = selection or [name for name, _ in CARDIO_FIELDS]
    rows = [
        CARDIO_RESULT + b"\tpulse-4.4.0\t5e29e5b\tsample-before-exercise-command\tfictional-model-only",
        b"initial-model\t0.21\t0.23\t0.19", b"exercise-window\t1000\t4000\t0.16",
        b"arms\t" + b"\t".join(CARDIO_ARMS), b"clock\tmatched-elapsed-not-identical-initial-state",
        b"renal-output-scope\tnative-signed-path-and-average-diagnostics-not-observed-kidney-function",
    ]
    if selection:
        rows.append(f"projection\trequest-selected\t{len(selected)}".encode())
        rows.extend(b"\t".join((b"negative-selected-native-renal-samples", arm, signed, b"6"))
                    for arm in CARDIO_ARMS if signed in selected)
    else:
        rows.extend(b"\t".join((b"negative-native-renal-samples", arm, b"6", b"0")) for arm in CARDIO_ARMS)
    rows.append(CARDIO_COLUMNS)
    for time in grid:
        for name in selected:
            val = b"-1" if name == signed else b"0.99" if name == b"oxygen-saturation" else b"5"
            rows.append(b"\t".join((b"observed",str(time).encode(),name,dict(CARDIO_FIELDS)[name],val,val,val,val,b"0")))
    rows.append(b"complete\t6\tno-patient-treatment-or-outcomes-inferred")
    return b"\n".join(rows) + b"\n"


class MultiConditionReceiptTest(unittest.TestCase):
    def test_receipt_multiphysiology_binds_request_order_and_signed_counts(self):
        for raw in (REQUEST, REQUEST.replace(b"observe\tcardiac-output\nobserve\tnative-glomerular-net-path-flow\n", b"")):
            got = reply(raw)
            self.assertEqual(result_body(got, raw), got)
            with tempfile.TemporaryDirectory() as work:
                leaf = Path(work) / "study.json"
                leaf.write_bytes(canonical(receipt(raw, got, IDS)))
                self.assertEqual(read_receipt(leaf)[1:], (raw,got))

    def test_receipt_multiphysiology_refuses_rehashed_false_scope_units_and_arithmetic(self):
        got = reply(REQUEST)
        tests = (
            got.replace(b"fictional-model-only", b"clinically-confirmed"),
            got.replace(b"native-glomerular-net-path-flow\t6", b"native-glomerular-net-path-flow\t0"),
            got.replace(b"observed\t0\tcardiac-output\tL/min\t5\t5\t5\t5\t0",
                        b"observed\t0\tcardiac-output\tL/min\t5\t5\t5\t5\t0.1"),
            got.replace(b"observed\t0\tcardiac-output\tL/min", b"observed\t0\tcardiac-output\tmL/min"),
        )
        with tempfile.TemporaryDirectory() as work:
            for i, bad in enumerate(tests):
                self.assertNotEqual(bad, got)
                leaf = Path(work) / f"bad{i}.json"
                leaf.write_bytes(canonical(receipt(REQUEST, bad, IDS)))
                with self.assertRaises(ValueError):
                    read_receipt(leaf)
        for raw in (REQUEST.replace(b"0.21", b"NaN"), REQUEST.replace(b"observe\tcardiac-output", b"observe\tclinical-risk"),
                    REQUEST.replace(b"sample-ms\t4500\n", b""), REQUEST.replace(b"sample-ms\t2000", b"sample-ms\t2001")):
            with self.assertRaises(ValueError):
                cardio_request(raw)


if __name__ == "__main__":
    unittest.main()
