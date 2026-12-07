"""Portable native parser evidence checks; the vendor wheel is not in this suite."""
import unittest

import preflight_local_cellml_bundle as preflight


class NativeParserReport(unittest.TestCase):
    def test_native_cellml_preflight_requires_complete_bounded_typed_findings(self):
        self.assertEqual(preflight.checked_result(b'{"errors":8,"warnings":0}\n',0),
                         {"errors":8,"warnings":0})
        for payload, code in ((b'{"errors":0,"warnings":0}',2),
                              (b'{"errors":false,"warnings":0}',0),
                              (b'{"errors":0,"warnings":NaN}',0),
                              (b'{"errors":0,"warnings":0,"executed":true}',0),
                              (b'{"errors":0,"errors":8,"warnings":0}',0),
                              (b'{"errors":-1,"warnings":1}',0),
                              (b'{"errors":0,"warnings":20001}',0),
                              (b'{"errors":0,"warnings":1}'+b' '*256,0)):
            with self.subTest(payload=payload, code=code):
                with self.assertRaises(ValueError):
                    preflight.checked_result(payload, code)
