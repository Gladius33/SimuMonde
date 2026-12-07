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

    def test_native_replay_inventories_reject_unknown_helpers_and_nonlocal_fixture_names(self):
        import json
        record={k:"a"*64 for k in verify.VENDOR_LIMITS}
        record.update(schema=verify.LOCK,pulse_manifest="b"*64,
                      cellml_worker_files={k:"c"*64 for k in verify.HELPERS})
        self.assertEqual(verify.exact_inventory(json.dumps(record).encode()),record)
        for bad in (record|{"extra":"x"},record|{"cellml_worker_files":{"outside.py":"d"*64}},
                    record|{"pulse_manifest":"unpinned"}):
            with self.assertRaises(ValueError):
                verify.exact_inventory(json.dumps(bad).encode())
        def manifest(names):
            return json.dumps({"files":[[n,"a"*64] for n in names],
                               "source_revision":verify.PULSE_REVISION,"source_workbook_sha256":verify.PULSE_SOURCE}).encode()
        self.assertEqual(verify.technical_files(manifest(["patients/StandardMale.json"])),
                         {"patients/StandardMale.json":"a"*64})
        for names in (["../parent"],["paths//duplicate"],[".hidden/../data"],["/absolute"],
                      ["X:\\local"],["duplicate","duplicate"],["folder","folder/inside"],
                      [verify.DATA_MANIFEST]):
            with self.assertRaises(ValueError):
                verify.technical_files(manifest(names))

    def test_pinned_cross_provider_reports_publish_without_overwriting_prior_evidence(self):
        with tempfile.TemporaryDirectory() as work:
            root=Path(work)
            report=root/"current.json"
            original=b'{"byte_identical_fresh_execution":true}\n'
            verify.publish_report(report,original)
            self.assertEqual(report.read_bytes(),original)
            entries=list(root.iterdir())
            with self.assertRaises(FileExistsError):
                verify.publish_report(report,b'{"result_authenticated":true}\n')
            self.assertEqual(list(root.iterdir()),entries)
            self.assertEqual(report.read_bytes(),original)
            with self.assertRaises(OSError):
                verify.publish_report(root/"missing"/"report.json",original)
