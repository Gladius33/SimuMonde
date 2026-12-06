"""Portable offline contract tests; no native dependency or runtime is imported."""
import importlib.util
import json
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest

PARENT=Path(__file__).resolve().parents[1]
spec=importlib.util.spec_from_file_location("_runner_cross_kit",PARENT/"run-cross-inert-kit.py")
runner=importlib.util.module_from_spec(spec)
spec.loader.exec_module(runner)
kit=runner.KIT
REV="b"*40


class CrossKit(unittest.TestCase):
    def test_cross_inert_archive_is_separate_and_rejects_all_extra_vendor_content(self):
        with tempfile.TemporaryDirectory() as work:
            path=Path(work)/"kit.zip"
            sources={name:b"tracked helper" for name in kit.helper_paths(False,False,False,True)}
            files=sources|{kit.ARCHIVE:b"verified Rust bytes"}
            files[kit.MANIFEST]=kit.canonical(kit.metadata(files,REV,with_cross_inert=True))
            raw=kit.encode(files)
            path.write_bytes(raw)
            for args in ({},{"with_osp":True},{"with_router":True},{"with_transport":True},
                         {"with_cross_inert":True,"with_router":True}):
                with self.assertRaises(ValueError):
                    kit.check_kit(path,kit.sha(raw),REV,**args)
            meta,checked=kit.check_kit(path,kit.sha(raw),REV,with_cross_inert=True)
            self.assertEqual(checked,files)
            self.assertEqual(meta["schema"],kit.CROSS_INERT_SCHEMA)
            self.assertFalse(meta["includes_native_provider"])
            for unwanted in ("S3_reduced.xml","road/libroadrunner.so","libOSPSuite.SimModelNative.so"):
                extra=kit.encode(files|{unwanted:b"forbidden"})
                path.write_bytes(extra)
                with self.assertRaisesRegex(ValueError,"kit members"):
                    kit.check_kit(path,kit.sha(extra),REV,with_cross_inert=True)

    def test_cross_inert_preflight_never_loads_operator_paths_and_requires_all_for_execute(self):
        dummy={field:None for field in runner.PROVIDERS}
        runner.validate_configuration(SimpleNamespace(execute=False,**dummy))
        runner.validate_configuration(SimpleNamespace(execute=True,**{k:Path("not opened") for k in dummy}))
        for opts in (SimpleNamespace(execute=True,**dummy),
                     SimpleNamespace(execute=False,**{**dummy,"osp_fixture":Path("not opened")})):
            with self.assertRaisesRegex(ValueError,"requires all operator paths"):
                runner.validate_configuration(opts)

    def test_cross_inert_installed_comparison_checks_every_coordinate_and_exact_input(self):
        request=b"fake bounded request for unit test"
        sample=lambda i:{"coordinate_milli":i*200,"osp_fraction":1,"roadrunner_fraction":1,"analytic_fraction":1}
        case={"rows":[sample(i) for i in range(21)]}
        ref={"intent":runner.SCOPE.decode("ascii"),"request_sha256":kit.sha(request),
             "cases":[case,case],"clinical_validation":False,"state_coupling":False,
             "biological_model_equivalence":False}
        columns=b"columns\tcoordinate-milli-dimensionless\tosp-reference\troad-reference\tanalytic-reference\tosp-alternative\troad-alternative\tanalytic-alternative"
        rows=[f"sample\t{i*200}\t1\t1\t1\t1\t1\t1".encode("ascii") for i in range(21)]
        raw=b"\n".join([runner.RESULT,columns,*rows,runner.COMPLETE])+b"\n"
        self.assertEqual(runner.compare_reference(raw,kit.canonical(ref),request),0.)
        with self.assertRaisesRegex(ValueError,"rows disagree"):
            runner.compare_reference(raw.replace(rows[-1],rows[-1][:-1]+b"0"),kit.canonical(ref),request)
        with self.assertRaisesRegex(ValueError,"scope and input"):
            runner.compare_reference(raw,kit.canonical(ref),request+b"changed")


if __name__=="__main__":
    unittest.main()
