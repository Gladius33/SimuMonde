from pathlib import Path
import runpy
import tempfile
import unittest

from receipt_traces import CARDIO_ARMS, CARDIO_COLUMNS, CARDIO_PRESET_ARMS, CARDIO_PRESET_COLUMNS
from study_inputs import (CARDIO_FIELDS, CARDIO_MODEL, CARDIO_PRESET_MODEL, CARDIO_PRESET_RESULT,
                          CARDIO_RESULT, NEUTRAL_SCHEMA, cardio_request)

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


def reply(raw, *, preset=False):
    parsed = cardio_request(raw, preset=preset)
    _, _, _, _, grid, selection = parsed[:6]
    arms = CARDIO_PRESET_ARMS if preset else CARDIO_ARMS
    schema = CARDIO_PRESET_RESULT if preset else CARDIO_RESULT
    columns = CARDIO_PRESET_COLUMNS if preset else CARDIO_COLUMNS
    signed = b"native-glomerular-net-path-flow"
    selected = selection or [name for name, _ in CARDIO_FIELDS]
    rows = [
        schema + b"\tpulse-4.4.0\t5e29e5b\tsample-before-exercise-command\tfictional-model-only",
        b"initial-model\t0.21\t0.23\t0.19", b"exercise-window\t1000\t4000\t0.16",
        b"arms\t" + b"\t".join(arms), b"clock\tmatched-elapsed-not-identical-initial-state",
        b"renal-output-scope\tnative-signed-path-and-average-diagnostics-not-observed-kidney-function",
    ]
    if preset:
        rows.insert(3, f"virtual-preset\t{parsed[6]}\tfixed-model-only-no-care-settings".encode())
    size=str(len(grid)).encode()
    if selection:
        rows.append(f"projection\trequest-selected\t{len(selected)}".encode())
        rows.extend(b"\t".join((b"negative-selected-native-renal-samples", arm, signed, size))
                    for arm in arms if signed in selected)
    else:
        rows.extend(b"\t".join((b"negative-native-renal-samples", arm, size, b"0")) for arm in arms)
    rows.append(columns)
    for time in grid:
        for name in selected:
            val = b"-1" if name == signed else b"0.99" if name == b"oxygen-saturation" else b"5"
            rows.append(b"\t".join((b"observed",str(time).encode(),name,dict(CARDIO_FIELDS)[name],val,val,val,val,b"0")))
    rows.append(b"complete\t" + size + b"\tno-patient-treatment-or-outcomes-inferred")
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


    def test_receipt_preset_rejects_rehashed_pre_command_effect_even_with_correct_arithmetic(self):
        request = REQUEST.replace(CARDIO_MODEL, CARDIO_PRESET_MODEL).replace(
            b"observe\tcardiac-output", b"parameter\tvirtual-preset-ms\t2000\nobserve\tcardiac-output")
        got = reply(request, preset=True)
        self.assertEqual(result_body(got, request), got)
        self.assertIn(b"preset-by-model-interaction", got)
        corrupt = got.replace(b"observed\t2000\tcardiac-output\tL/min\t5\t5\t5\t5\t0",
                              b"observed\t2000\tcardiac-output\tL/min\t5\t6\t5\t5\t-1")
        self.assertNotEqual(corrupt, got)
        with tempfile.TemporaryDirectory() as work:
            bad = Path(work) / "forged.json"
            bad.write_bytes(canonical(receipt(request, corrupt, IDS)))
            with self.assertRaisesRegex(ValueError, "changed before its boundary"):
                read_receipt(bad)
        for edited in (request.replace(b"virtual-preset-ms\t2000", b"virtual-preset-ms\t1000"),
                       request.replace(b"virtual-preset-ms", b"device-dose")):
            with self.assertRaises(ValueError):
                cardio_request(edited, preset=True)


if __name__ == "__main__":
    unittest.main()
