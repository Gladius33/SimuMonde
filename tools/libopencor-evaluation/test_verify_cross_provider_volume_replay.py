import hashlib
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest

import verify_cross_provider_volume_replay as verify


class PinnedTwoProviderReceipt(unittest.TestCase):
    def test_pinned_cross_provider_receipt_never_opens_unchecked_files_or_needs_native_engines(self):
        with tempfile.TemporaryDirectory() as work:
            root=Path(work)
            selected={"binary": b"offline verifier bytes","request": b"reviewed request","result": b"saved output"}
            options=vars(SimpleNamespace(target_bundle_sha256="b"*64))
            for key, raw in selected.items():
                p=root/key
                p.write_bytes(raw)
                options.update({key:p,key+"_sha256":hashlib.sha256(raw).hexdigest()})
            args=SimpleNamespace(**options)
            self.assertEqual(verify.pinned_inputs(args),selected)
            (root/"result").write_bytes(b"edited output")
            with self.assertRaises(ValueError):
                verify.pinned_inputs(args)

    def test_pinned_cross_provider_summary_requires_exact_provider_clock_and_bundle(self):
        pin="b"*64
        raw=(f"{verify.AUDIT_OK}\nsource\tpulse-4.4.0\t5e29e5b\t2000\ttidal-volume\tmL\t511.857518664\n"
             f"target\t{pin}\t511858\tmicrolitres\t6\n").encode()
        self.assertEqual(verify.audit_summary(raw,pin),
                         {"handoff_ms":2000,"target_microlitres":511858,"target_samples":6})
        for altered in (raw.replace(b"5e29e5b",b"unknown"),raw.replace(b"\t2000\t",b"\t4001\t"),
                        raw.replace(b"\t6\n",b"\t66\n"),raw.replace(b"\tmL\t",b"\tL\t")):
            with self.assertRaises(ValueError):
                verify.audit_summary(altered,pin)
        with self.assertRaises(ValueError):
            verify.audit_summary(raw,"c"*64)
