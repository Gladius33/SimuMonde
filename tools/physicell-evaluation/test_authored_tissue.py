"""Portable bounded assay request tests; the vendor executable is not used."""
import unittest

from authored_tissue import Assay,parse

REQUEST=b"simumonde-fictional-tissue-assay-v1\nseed-left\t17\nseed-right\t29\nhorizon-min\t120\n"


class AuthoredTissue(unittest.TestCase):
    def test_authored_tissue_accepts_only_distinct_technical_seeds_and_supported_horizons(self):
        self.assertEqual(parse(REQUEST),Assay(17,29,120))
        self.assertEqual(parse(REQUEST).dates,(0,60,120))
        self.assertEqual(parse(REQUEST.replace(b"120",b"180")).dates,(0,60,120,180))
        for bad in (
            REQUEST.replace(b"29",b"17"),REQUEST.replace(b"29",b"0"),REQUEST.replace(b"29",b"-1"),
            REQUEST.replace(b"29",b"029"),REQUEST.replace(b"29",b"9999999999"),
            REQUEST.replace(b"120",b"119"),REQUEST.replace(b"horizon-min",b"patient-vital"),
            REQUEST+b"treatment-dose\t1\n",REQUEST.replace(b"\n",b"\r\n"),
        ):
            with self.subTest(bad=bad),self.assertRaises(ValueError):
                parse(bad)


if __name__=="__main__":
    unittest.main()
