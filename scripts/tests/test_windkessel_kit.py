"""Portable checks of the offline handoff (no native dependency)."""
import importlib.util
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest

PARENT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("_windkessel_runner_test", PARENT / "run-windkessel-kit.py")
runner = importlib.util.module_from_spec(spec)
spec.loader.exec_module(runner)
kit = runner.KIT
REV = "c" * 40
FMU, DIRECT = "d" * 64, "e" * 64
REQUEST = b"simumonde-windkessel-reference-stdin-v1\nsetting\tknown-phase\n"


class WindkesselKit(unittest.TestCase):
    def test_strict_canonical_variant_and_no_vendor_members(self):
        with tempfile.TemporaryDirectory() as work:
            path = Path(work) / "kit.zip"
            files = {name: b"tracked source" for name in kit.helper_paths(False, with_windkessel=True)}
            files[kit.ARCHIVE] = b"Rust bytes"
            files[kit.MANIFEST] = kit.canonical(kit.metadata(files, REV, with_windkessel=True))
            raw = kit.encode(files)
            path.write_bytes(raw)
            for args in ({}, {"with_unitless_ledger": True}, {"with_windkessel": True, "with_osp": True}):
                with self.assertRaises(ValueError):
                    kit.check_kit(path, kit.sha(raw), REV, **args)
            meta, checked = kit.check_kit(path, kit.sha(raw), REV, with_windkessel=True)
            self.assertEqual(checked, files)
            self.assertFalse(meta["includes_native_provider"])
            self.assertEqual(meta["schema"], kit.WINDKESSEL_SCHEMA)
            for asset in ("external/model.fmu", "direct.csv", "private-build.json", "fmpy.whl"):
                extra = kit.encode(files | {asset: b"not allowed"})
                path.write_bytes(extra)
                with self.assertRaisesRegex(ValueError, "kit members"):
                    kit.check_kit(path, kit.sha(extra), REV, with_windkessel=True)

    def test_preflight_has_no_side_channels_into_native_execution(self):
        empty = dict.fromkeys(runner.NATIVE_INPUTS)
        runner.validate(SimpleNamespace(execute=False, **empty))
        approved = dict.fromkeys(empty, Path("not read by validate")) | {"fmu_sha256": FMU, "direct_sha256": DIRECT}
        for case in (approved, approved | {"fmu": None}):
            with self.assertRaises(ValueError):
                runner.validate(SimpleNamespace(execute=False, **case))
        runner.validate(SimpleNamespace(execute=True, **approved))
        for case in (empty, approved | {"direct_sha256": "bad"}, approved | {"direct": None}):
            with self.assertRaises(ValueError):
                runner.validate(SimpleNamespace(execute=True, **case))
        self.assertEqual(runner.input_mode(REQUEST), "known-phase")
        with self.assertRaises(ValueError):
            runner.input_mode(REQUEST.replace(b"known-phase", b"arbitrary"))
        with self.assertRaises(ValueError):
            runner.preflight(b"anything else", "known-phase")

    def test_bound_and_grid_and_identity(self):
        trace = (f"simumonde-windkessel-reference-comparison-v1\tknown-phase\t{FMU}\t{DIRECT}\t"
                 "fixed-educational-component-only\noriginal-bounds\t1\t0.00000001\n"
                 "max-pressure-Pa\t0.39\t820\nmax-flow-m3-s\t3e-9\t120\n"
                 "complete\t251\taccepted\tnot-clinical-validation\n").encode("ascii")
        self.assertEqual(runner.metrics(trace, "known-phase", FMU, DIRECT),
                         {"max-pressure-Pa": {"maximum": "0.39", "time_ms": 820},
                          "max-flow-m3-s": {"maximum": "3e-9", "time_ms": 120}})
        for old, new in ((b"3e-9", b"2e-8"), (b"0.39", b"1.00001"), (b"0.39", b"NaN"),
                         (b"820", b"821"), (b"820", b"5020"), (b"251", b"250"),
                         (DIRECT.encode(), FMU.encode()), (b"not-clinical-validation", b"clinical-validation")):
            with self.subTest(old=old, new=new), self.assertRaises(ValueError):
                runner.metrics(trace.replace(old, new), "known-phase", FMU, DIRECT)


if __name__ == "__main__":
    unittest.main()
