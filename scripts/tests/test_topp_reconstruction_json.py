import importlib.util
from pathlib import Path
import unittest

PATH = Path(__file__).resolve().parents[1] / "topp-reconstruction-json.py"
spec = importlib.util.spec_from_file_location("topp_reconstruction_json", PATH)
CLIENT = importlib.util.module_from_spec(spec)
spec.loader.exec_module(CLIENT)
CONTRACT = (
    b"simumonde-topp-reference-v1\nclock\ttopp-source-model-day\n"
    b"synthetic-initial\t250\t2.8\t37\nsensitivity-factor\t0.45\n"
    b"compare-after\t7\nsample-model-day\t0\nsample-model-day\t7\n"
    b"sample-model-day\t30\nsample-model-day\t100\n"
)
DOCUMENT = b"immutable local JSON bytes"
OPERATOR = {"kit_sha256": "a"*64, "runtime_sha256": "b"*64, "binary_sha256": "c"*64, "revision": "a"*40}


def fixture():
    trace = "not a native trace: envelope-only test"
    phase = "parameter-change-not-applied"
    head = f"simumonde-topp-observed-checkpoint-v1\t{CLIENT.CLOCK}\t{CLIENT.MODEL_SHA}\t7\t{phase}\t{len(CONTRACT)}\t{len(trace)}\n"
    inner = head + CONTRACT.decode() + trace
    return dict(schema=CLIENT.CHECKPOINT, clock=CLIENT.CLOCK, scope=CLIENT.SCOPE, **OPERATOR,
                document_sha256=CLIENT.sha(DOCUMENT), compiled_request_sha256=CLIENT.sha(CONTRACT),
                source_model_day=7, boundary_phase=phase, native_state_archive=False,
                clinical_validation=False, reference_receipt_sha256="d"*64, worker_sha256="f"*64,
                model_sha256=CLIENT.MODEL_SHA, wheel_sha256=CLIENT.WHEEL_SHA,
                checkpoint_tsv=inner, checkpoint_tsv_sha256=CLIENT.sha(inner.encode()))


class ToppReconstructionTests(unittest.TestCase):
    def test_topp_json_checkpoint_binds_the_original_request_and_phase(self):
        item = fixture()
        raw = CLIENT.canonical(item)
        value, inner = CLIENT.verify_checkpoint(raw, CLIENT.sha(raw), DOCUMENT, CONTRACT, OPERATOR)
        self.assertEqual(value, item)
        self.assertEqual(inner, item["checkpoint_tsv"].encode())
        for doc, request, operator in (
            (DOCUMENT+b" ", CONTRACT, OPERATOR), (DOCUMENT, CONTRACT+b"\n", OPERATOR),
            (DOCUMENT, CONTRACT, {**OPERATOR, "kit_sha256": "d"*64}),
        ):
            with self.assertRaises(ValueError):
                CLIENT.verify_checkpoint(raw, CLIENT.sha(raw), doc, request, operator)

    def test_topp_json_checkpoint_rechecks_inner_scope_even_with_an_updated_digest(self):
        item = fixture()
        for bad in ({**item,"boundary_phase":"parameter-change-applied"},
                    {**item,"source_model_day":30},
                    {**item,"native_state_archive":True},
                    {**item,"model_sha256":"d"*64}):
            raw = CLIENT.canonical(bad)
            with self.assertRaises(ValueError):
                CLIENT.verify_checkpoint(raw, CLIENT.sha(raw), DOCUMENT, CONTRACT, OPERATOR)
        raw = CLIENT.canonical(item)
        with self.assertRaises(ValueError):
            CLIENT.verify_checkpoint(raw+b" ", CLIENT.sha(raw), DOCUMENT, CONTRACT, OPERATOR)
