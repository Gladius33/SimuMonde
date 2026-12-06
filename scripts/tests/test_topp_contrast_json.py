import importlib.util
from pathlib import Path
import unittest

PATH = Path(__file__).resolve().parents[1] / "topp-contrast-json.py"
spec = importlib.util.spec_from_file_location("topp_contrast_json", PATH)
CLIENT = importlib.util.module_from_spec(spec)
CASE = dict(scope="fictional-metabolic-subsystem-only",clock="topp-source-model-day",cut=7,grid=[0,7,30])
spec.loader.exec_module(CLIENT)


def wire():
    zero = "0.0000000000000000e0"
    lines = ["\t".join((CLIENT.HEADER,CASE["scope"],CASE["clock"],"7","numeric-recheck-only")),
             "\t".join(("columns","branch","source-model-day",*CLIENT.CHANNELS))]
    for branch in CLIENT.BRANCHES:
        for day in CASE["grid"]:
            delta = "-1.3000000000000000e2" if day==30 and branch==CLIENT.BRANCHES[0] else zero
            lines.append("\t".join(("delta",branch,str(day),delta,zero,zero)))
        lines.append("\t".join(("first-nonzero-sampled-delta",branch,"30" if branch==CLIENT.BRANCHES[0] else "none")))
    return ("\n".join([*lines,"complete\t6"])+"\n").encode()


class ToppContrastTests(unittest.TestCase):
    def test_topp_contrast_json_preserves_signed_values_and_unobserved_difference(self):
        actual = CLIENT.parse(wire(), CASE)
        prod, resp = [actual[k] for k in CLIENT.BRANCHES]
        self.assertEqual(prod["first_nonzero_sampled_delta"],30)
        self.assertEqual(prod["samples"][-1][CLIENT.CHANNELS[0]],"-1.3000000000000000e2")
        self.assertIsNone(resp["first_nonzero_sampled_delta"])

    def test_topp_contrast_json_refuses_reordered_mislabeled_or_preboundary_changes(self):
        raw=wire()
        for bad in (raw.replace(b"delta\tproduction-factor\t30",b"delta\tresponse-factor\t30"),
                    raw.replace(b"\t7\t0.0000",b"\t7\t1.0000"),
                    raw.replace(b"complete\t6",b"complete\t5"),
                    raw.replace(b"first-nonzero-sampled-delta\tproduction-factor\t30",b"first-nonzero-sampled-delta\tproduction-factor\t7"),
                    raw.replace(b"numeric-recheck-only",b"clinical-verified")):
            with self.assertRaises((ValueError, StopIteration)):
                CLIENT.parse(bad,CASE)
