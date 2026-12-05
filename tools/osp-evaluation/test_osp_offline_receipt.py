import json
import unittest

from verify_osp_offline_receipt import sha,verify

REV="a"*40
KIT="b"*64
INPUT=b"simumonde-inert-reference-v1\nreference\t7\t.25\nalternative\t12\t1.1\n"


def record():
    return dict(schema="simumonde-osp-private-offline-report-v1",revision=REV,kit_sha256=KIT,
                request_sha256=sha(INPUT),preflight="accepted",includes_vendor_assets=False,
                clinical_validation=False,treatment_modeled=False,delivery_authorized=False,
                runtime_sha256="c"*64,program_sha256="d"*64,native_executed=False)


class OspReceipt(unittest.TestCase):
    def test_offline_osp_receipt_cannot_promote_a_preflight_or_false_scope(self):
        def render(data):
            return json.dumps(data).encode("ascii")
        d=render(record())
        status=verify(d,INPUT,sha(d),KIT,REV)
        self.assertEqual(status["kind"],"preflight-only")
        self.assertFalse(status["provider_was_executed_by_verifier"])
        for bad in (record()|{"clinical_validation":True},record()|{"native_executed":True},
                    record()|{"request_sha256":"0"*64},record()|{"treatment_modeled":True}):
            d=render(bad)
            with self.assertRaises(ValueError):
                verify(d,INPUT,sha(d),KIT,REV)


if __name__=="__main__":
    unittest.main()
