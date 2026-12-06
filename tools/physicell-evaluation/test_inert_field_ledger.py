"""Portable mathematical conformance without loading either optional native solver."""
import unittest
from inert_field_ledger_verify import END, SCHEMA, WIRE_OUT, reference, road_request, schedule, verify
from inert_exchange import parse, reference as source_reference

REQ=SCHEMA+b"\nsource-coefficient-milli\t250\n"


def make_source():
    return [list(row) for row in source_reference(parse(road_request(REQ)))]


def wire(observed,at_end=True):
    fields=reference(observed,at_end)
    return b"\n".join([WIRE_OUT]+[
        "\t".join(["sample",str(i),str(observed[i]),*[f"{float(x):.17g}" for x in points]]).encode("ascii")
        for i,points in enumerate(fields)]+[END])+b"\n"


class InertLedger(unittest.TestCase):
    def test_inert_field_handoff_checks_conservation_and_rejects_wrong_same_mass_boundary_order(self):
        source=make_source()
        expected=schedule(REQ,source)
        report=verify(REQ,source,wire(expected))
        self.assertEqual(report["field_values_checked"],72)
        self.assertFalse(report["feedback_modelled"])
        self.assertAlmostEqual(report["rows"][3]["source_remaining"]+report["rows"][3]["field_total"],1.)
        with self.assertRaisesRegex(ValueError,"causality or reflecting"):
            verify(REQ,source,wire(expected,at_end=False))

    def test_inert_field_ledger_rejects_incompatible_input_source_grid_and_embedded_nul(self):
        source=make_source()
        expected=schedule(REQ,source)
        with self.assertRaises(ValueError):
            verify(REQ.replace(b"250",b"251"),source,wire(expected))
        source[2][0]+=0.01
        with self.assertRaises(ValueError):
            verify(REQ,source,wire(expected))
        with self.assertRaises(ValueError):
            verify(REQ,make_source(),wire(expected).replace(b"sample\t3\t",b"sample\t3\0\t"))


    def test_inert_field_receipt_rechecks_derived_ledger_and_never_authenticates_native_origin(self):
        from unittest.mock import patch
        from inert_field_ledger import canonical, check, receipt
        src=make_source()
        expected=schedule(REQ,src)
        body=receipt(REQ,src,wire(expected),"a"*64)
        with patch("inert_field_ledger.evaluate",side_effect=AssertionError), patch("inert_field_ledger.field_capture",side_effect=AssertionError):
            self.assertEqual(check(canonical(body)),body)
            for edit in ({"authentic_native_origin_established":True},{"transfer_sha256":"0"*64},
                         {"verified":{}},{"source":"unapproved"}):
                with self.assertRaises(ValueError):
                    check(canonical({**body,**edit}))


if __name__=="__main__":
    unittest.main()
