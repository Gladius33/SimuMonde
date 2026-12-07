import math
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import xml.etree.ElementTree as ET

import audit_ebos
from ebos_sheet import NS, column, decode, read_controls
from growth_models import fit_growth


class ExternalGrowthAuditTest(unittest.TestCase):
    def test_strict_spreadsheet_column_and_no_formulas(self):
        self.assertEqual([column(s) for s in ("A4", "L4", "AJ4", "AK4")], [1, 12, 36, 37])
        with self.assertRaises(ValueError):
            column("AJ0")
        cell = ET.fromstring(f'<c xmlns="{NS[1:-1]}"><f>1+1</f><v>2</v></c>')
        with self.assertRaisesRegex(ValueError, "formula"):
            decode(cell, [])

    def test_organize_control_preserves_elapsed_days_and_rejects_duplicate(self):
        header = ("study", "Days Post-Implantation", None, 16, 20, 22)
        mouse = (None, "Vehicle", "A", 60, 120, None)
        self.assertEqual(list(audit_ebos.organize_controls([header, mouse])),
                         [("study", ((16, 60), (20, 120), (22, None)))])
        for bad in (mouse, (None, "Treatment", "B", 10, 20, None)):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                list(audit_ebos.organize_controls([header, mouse, bad]))

    def test_external_audit_has_no_fits_from_future_and_reports_insufficient_coverage(self):
        pts = [(d, math.exp(0.1*d)) for d in range(20, 25)] + [(27, 16.0), (30, 21.0)]
        with patch.object(audit_ebos, "fit_growth", wraps=fit_growth) as fits:
            answer = audit_ebos.evaluate([("example", pts)])
        self.assertTrue(all(call.args[0] == [(d-19, v) for d, v in pts[:5]]
                            for call in fits.call_args_list))
        self.assertEqual(answer["observations_by_day"], {3: 1})
        self.assertEqual(answer["status"], "insufficient-coverage")
        self.assertEqual(answer["metrics"], {})

    def test_subject_weighted_metric_does_not_weight_by_collection_frequency(self):
        short = [(d, 2.0) for d in range(1, 6)] + [(6, 2.0)]
        long = [(d, 2.0) for d in range(1, 6)] + [(6, 4.0), (7, 4.0), (8, 4.0)]
        a = audit_ebos.evaluate([("a", short)]*5 + [("b", long)]*5)
        self.assertEqual(a["heldout_observations"], 20)
        error = a["metrics"]["last-observation"]
        self.assertAlmostEqual(error["macro_subject_mae_log"], 0.5*math.log(2))
        self.assertAlmostEqual(error["pooled_mae_log"], 0.75*math.log(2))

    def test_requires_exact_published_workbook_before_reading_any_archive(self):
        with tempfile.TemporaryDirectory() as d:
            raw = Path(d) / "raw.xlsx"
            raw.write_bytes(b"not the identified file")
            with self.assertRaisesRegex(ValueError, "pinned"):
                read_controls(raw)


if __name__ == "__main__":
    unittest.main()
