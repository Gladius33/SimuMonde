"""Portable installed-kit checks that do not execute either optional vendor solver."""
import importlib.util
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest

PARENT=Path(__file__).resolve().parents[1]
spec=importlib.util.spec_from_file_location("_unitless_runner_test",PARENT/"run-unitless-ledger-kit.py")
runner=importlib.util.module_from_spec(spec)
spec.loader.exec_module(runner)
kit=runner.KIT
REV="c"*40


class UnitlessLedgerKit(unittest.TestCase):
    def test_unitless_ledger_kit_variant_preserves_prior_variants_and_rejects_vendor_members(self):
        with tempfile.TemporaryDirectory() as work:
            path=Path(work)/"kit.zip"
            sources={name:b"tracked helper" for name in kit.helper_paths(False,with_unitless_ledger=True)}
            files=sources|{kit.ARCHIVE:b"Rust bytes"}
            files[kit.MANIFEST]=kit.canonical(kit.metadata(files,REV,with_unitless_ledger=True))
            raw=kit.encode(files)
            path.write_bytes(raw)
            for args in ({},{"with_osp":True},{"with_cross_inert":True},
                         {"with_unitless_ledger":True,"with_router":True}):
                with self.assertRaises(ValueError):
                    kit.check_kit(path,kit.sha(raw),REV,**args)
            meta,checked=kit.check_kit(path,kit.sha(raw),REV,with_unitless_ledger=True)
            self.assertEqual(checked,files)
            self.assertFalse(meta["includes_native_provider"])
            self.assertEqual(meta["schema"],kit.UNIT_LEDGER_SCHEMA)
            for asset in ("BioFVM/lib.so","data.xml","vendor.whl","scenario-receipt.json"):
                extra=kit.encode(files|{asset:b"not allowed"})
                path.write_bytes(extra)
                with self.assertRaisesRegex(ValueError,"kit members"):
                    kit.check_kit(path,kit.sha(extra),REV,with_unitless_ledger=True)

    def test_unitless_ledger_preflight_refuses_native_inputs_and_checks_intermediate_boundary(self):
        args={k:None for k in runner.OPERATOR}
        runner.validate(SimpleNamespace(execute=False,**args))
        valid={k:Path("not opened") for k in args}|{"field_sha256":"a"*64,"boundary":3}
        runner.validate(SimpleNamespace(execute=True,**valid))
        for bad in (SimpleNamespace(execute=False,**valid),SimpleNamespace(execute=True,**args),
                    SimpleNamespace(execute=True,**{**valid,"boundary":0})):
            with self.assertRaises(ValueError):
                runner.validate(bad)

    def test_unitless_ledger_installed_rows_must_match_checked_source_and_field_coordinates(self):
        request=b"unit test input without native execution"
        field="a"*64
        header=b"columns\tboundary\tcumulative-trillionths\tsource-remaining\tfield-total\tfield-0\tfield-1\tfield-2\tfield-3\tfield-4\tfield-5\tfield-6\tfield-7"
        output=b"\n".join([runner.RESULT,header,*
                           (f"sample\t{i}\t0\t1\t0".encode()+b"\t0"*8 for i in range(9)),
                           runner.COMPLETE])+b"\n"
        trace="\n".join(["header",*(f"sample\t{i}\t0"+"\t0"*8 for i in range(9)),"complete"])+"\n"
        body={"schema":"simumonde-inert-field-ledger-receipt-v1","request_sha256":kit.sha(request),
              "expected_field_binary_sha256":field,"field_trace":trace,"field_sha256":kit.sha(trace.encode("ascii")),
              "verified":{"scope":"unitless-cell-free-mathematics-only","field_values_checked":72,
                          "clinical_validation":False,"contains_cells":False,"feedback_modelled":False,
                          "rows":[{"rounded_transfer_trillionths":0,"source_remaining":1,"field_total":0} for _ in range(9)]}}
        self.assertEqual(runner.compare(output,kit.canonical(body),request,field),0.)
        with self.assertRaisesRegex(ValueError,"do not bind|does not bind"):
            runner.compare(output,kit.canonical(body),request,"b"*64)
        self.assertIn(b"sample\t8\t0\t1",output)
        with self.assertRaisesRegex(ValueError,"numerical values differ"):
            runner.compare(output.replace(b"sample\t8\t0\t1",b"sample\t8\t0\t0"),kit.canonical(body),request,field)


if __name__=="__main__":
    unittest.main()
