#!/usr/bin/env python3
"""Prove the offline regression uses each archived cell's actual precision."""
from decimal import Decimal
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from upstream_sinus_archive import COLUMNS, SAMPLE_MS, compare, reference_rows


class SinusArchive(unittest.TestCase):
    def test_comparison_uses_decimal_printed_precision_not_arbitrary_clinical_threshold(self):
        ref = {t: tuple(Decimal("30.00") for _ in COLUMNS) for t in SAMPLE_MS}
        live = {t: tuple(Decimal("29.996") for _ in COLUMNS) for t in SAMPLE_MS}
        good = compare(ref,live)
        self.assertEqual(good["comparisons_within_printed_half_bin"],48)
        self.assertFalse(good["independent_clinical_validation"])
        live[0] = (Decimal("30.006"), *live[0][1:])
        self.assertEqual(compare(ref,live)["comparisons_within_printed_half_bin"],47)
        del live[0]
        with self.assertRaises(ValueError):
            compare(ref,live)

    def test_archive_must_match_known_upstream_sha512_before_parsing(self):
        with TemporaryDirectory() as work:
            bad = Path(work)/"not-trusted.zip"
            bad.write_bytes(b"not the authoritative archive")
            with self.assertRaisesRegex(ValueError, "SHA-512"):
                reference_rows(bad)


if __name__ == "__main__":
    unittest.main()
