import json
import unittest

from incretins_figure_alignment import _patch_literal, align
from incretins_figure_metrics import evaluate, MODELED_ROUNDED_PEAKS
from incretins_reference import PATHS


def trace(peak,*,unit="µmol/l",trial=None):
    axis=list(range(461))
    if trial=="clock":
        axis[60]=59.5
    seq=[0.000001]*461
    seq[60]=peak
    seq[170]=peak
    seq[421]=peak*10
    seq[59]=peak*12
    data={name:{"unit":unit if name=="active_glp1" else units,"data":seq}
          for name,(_,units) in PATHS.items()}
    return json.dumps({"times":axis,"observed":data,"tolerance_reduced":False}).encode()


class IncretinsFigureReproductionTest(unittest.TestCase):
    def records(self):
        return {k:trace(v/1e6) for k,v in MODELED_ROUNDED_PEAKS.items()}

    def test_only_closed_infusion_window_and_earliest_tied_peak_are_compared(self):
        answer=evaluate(self.records())
        self.assertEqual(answer["closed_phase_minutes"],[60,420])
        self.assertEqual(answer["samples_in_phase_per_branch"],361)
        self.assertTrue(answer["all_in_band"])
        self.assertTrue(all(v["peak_model_minute"]==60 for v in answer["branches"].values()))
        self.assertFalse(answer["observed_data_comparison"])
        self.assertFalse(answer["clinical_validation"])

    def test_disagreement_is_preserved_instead_of_rescoring_or_relabeling(self):
        data=self.records()
        data["middle"]=trace(0.000022)
        answer=evaluate(data)
        self.assertFalse(answer["all_in_band"])
        self.assertFalse(answer["branches"]["middle"]["within_prespecified_band"])
        self.assertEqual(answer["branches"]["middle"]["peak_pmol_per_l"],22)

    def test_other_observable_unit_or_clock_cannot_substitute(self):
        for insert in (trace(0.000022,unit="mg/L"),trace(0.000022,trial="clock")):
            data=self.records()
            data["control"]=insert
            with self.assertRaises(ValueError):
                evaluate(data)

    def test_published_model_pin_and_literal_only_edit(self):
        raw=b'<P id="99" path="a" unit="min" value="80"/>'
        self.assertEqual(_patch_literal(raw,99,"a","min",b"60"),raw.replace(b'"80"',b'"60"'))
        with self.assertRaises(ValueError):
            _patch_literal(raw.replace(b'unit=',b'formulaId="77" unit='),99,"a","min",b"60")
        with self.assertRaises(ValueError):
            align(raw)


if __name__ == "__main__":
    unittest.main()
