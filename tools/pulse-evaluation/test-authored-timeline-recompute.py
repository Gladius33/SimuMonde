#!/usr/bin/env python3
"""A fictitious extended receipt is not published until a recomputed prefix agrees."""
import contextlib
import hashlib
import io
import json
from pathlib import Path
import runpy
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch

here = Path(__file__).parent
tool = runpy.run_path(str(here / "p01-study.py"))
example = runpy.run_path(str(here / "test-authored-timeline-extension.py"))
SHORT, TRACE, IDENTITY, extension = (example[k] for k in ("SHORT", "TRACE", "IDENTITY", "extension"))
pack = example["pack"]
check = tool["recompute_timeline_extension"]
main = tool["main"]

def pin(data):
    return hashlib.sha256(data).hexdigest()


class RecomputeTimeline(unittest.TestCase):
    def setUp(self):
        self.short = pack(SHORT, TRACE)
        self.long, self.result = extension()
        self.pin = pin(self.short)

    def test_timeline_recompute_refuses_invalid_plan_pin_and_identity_before_runner(self):
        run = Mock(side_effect=RuntimeError("should not start"))
        bad_identity = {**IDENTITY, "rust_api_sha256":"0"*64}
        wrong_profile = self.long.replace(b"female\t43", b"female\t44")
        with patch.dict(check.__globals__, run_study=run):
            for digest, request, identity, reason in (
                ("0"*64,self.long,IDENTITY,"operator-supplied digest"),
                (self.pin,self.long,bad_identity,"execution identity"),
                (self.pin,wrong_profile,IDENTITY,"profile or initial state"),
                (self.pin,SHORT,IDENTITY,"observation grid"),
            ):
                with self.assertRaisesRegex(ValueError,reason):
                    check(self.short,digest,request,identity,Path("rust"),Path("pulse"),Path("data"))
        run.assert_not_called()

    def run_cli(self, old, recipe, target, worker):
        argv = ["p01-study","timeline-extend",str(old),"--receipt-sha",self.pin,"--request",str(recipe),
                "--output",str(target),"--rust","rust","--pulse","pulse","--data","data",
                "--rust-sha",IDENTITY["rust_api_sha256"],"--pulse-sha",IDENTITY["pulse_probe_sha256"],
                "--manifest-sha",IDENTITY["technical_manifest_sha256"]]
        stdout,stderr=io.StringIO(),io.StringIO()
        with patch.object(sys,"argv",argv), patch.dict(main.__globals__,run_study=worker), \
                contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
            code=main()
        return code,stdout.getvalue(),stderr.getvalue()

    def test_timeline_recompute_atomically_publishes_only_matching_extended_receipt(self):
        run=Mock(return_value=self.result)
        with tempfile.TemporaryDirectory() as work:
            folder=Path(work);old,recipe,target=[folder/x for x in ("old.json","long.tsv","new.json")]
            old.write_bytes(self.short);recipe.write_bytes(self.long)
            code,out,err=self.run_cli(old,recipe,target,run)
            self.assertEqual((code,err),(0,""))
            report=json.loads(out)
            receipt,req,result=tool["read_receipt"](target)
            self.assertEqual((req,result),(self.long,self.result))
            self.assertEqual(receipt["identity"],IDENTITY)
            self.assertEqual(report["matched_rows"],8)
            self.assertEqual(report["extended_receipt_sha256"],pin(target.read_bytes()))
            self.assertIs(report["recomputed_from_start"],True)
            self.assertIs(report["native_state_restored"],False)
            self.assertIs(report["clinical_validation"],False)
            self.assertEqual(old.read_bytes(),self.short)
            self.assertEqual(recipe.read_bytes(),self.long)
            saved=target.read_bytes()
            code,out,err=self.run_cli(old,recipe,target,run)
            self.assertEqual((code,out),(2,""))
            self.assertIn("new output path",err)
            self.assertEqual(target.read_bytes(),saved)
        run.assert_called_once()

    def test_timeline_recompute_drift_leaves_no_receipt_or_stdout(self):
        shifted=self.result.replace(b"commanded\t3000\t3\t0.95",b"commanded\t3000\t3\t0.951")
        self.assertNotEqual(shifted,self.result)
        run=Mock(return_value=shifted)
        with tempfile.TemporaryDirectory() as work:
            folder=Path(work);old,recipe,target=[folder/x for x in ("old.json","long.tsv","new.json")]
            old.write_bytes(self.short);recipe.write_bytes(self.long)
            code,out,err=self.run_cli(old,recipe,target,run)
            self.assertEqual((code,out),(2,""))
            self.assertIn("commanded prefix differs at 3000",err)
            self.assertFalse(target.exists())
            self.assertEqual(sorted(x.name for x in folder.iterdir()),["long.tsv","old.json"])
        run.assert_called_once()

if __name__ == "__main__":
    unittest.main()
