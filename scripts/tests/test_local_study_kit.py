"""Operator-input tests: no unpacked vendor code is executed."""
from hashlib import sha256
import importlib.util
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest

HERE=Path(__file__).resolve().parents[1]
spec=importlib.util.spec_from_file_location("_kit_runner_check",HERE/"run-local-study-kit.py")
runner=importlib.util.module_from_spec(spec)
spec.loader.exec_module(runner)


class StudyKitOperator(unittest.TestCase):
    def test_study_kit_requires_the_selected_engines_specific_operator_inputs(self):
        for model in runner.OPERATOR_INPUTS:
            bad=SimpleNamespace(provider_runtime=Path("/not-present"),provider_data=None,
                                provider_runtime_sha256=None,provider_data_sha256=None)
            with self.assertRaisesRegex(ValueError,"operator arguments"):
                runner.runtime_args(model,bad,Path("/not-present"),Path("/not-present"))
        with self.assertRaisesRegex(ValueError,"operator arguments"):
            runner.runtime_args("implicit",bad,Path("/not-present"),Path("/not-present"))

    def test_study_kit_pins_executable_bytes_and_preflight_never_loads_operator_paths(self):
        with tempfile.TemporaryDirectory() as work:
            folder=Path(work)
            file=folder/"probe"
            body=b"literal fixture bytes; never run"
            file.write_bytes(body)
            with self.assertRaisesRegex(ValueError,"do not match"):
                runner.executable_copy(file,"0"*64,folder)
            self.assertFalse((folder/"operator-provider").exists())
            copy=runner.executable_copy(file,sha256(body).hexdigest(),folder)
            self.assertEqual(copy.read_bytes(),body)
            bad=SimpleNamespace(execute=False,provider_runtime=file,provider_data=None,
                                provider_runtime_sha256=None,provider_data_sha256=None)
            with self.assertRaisesRegex(ValueError,"explicit execute"):
                runner.run(bad)

    def test_receipt_identity_binds_only_explicitly_checked_operator_bytes(self):
        with tempfile.TemporaryDirectory() as work:
            folder=Path(work)
            probe=folder/"probe"
            settings=folder/"settings"
            probe.write_bytes(b"approved mock probe, never executed")
            settings.write_bytes(b"mock immutable settings, never parsed")
            args=SimpleNamespace(provider_runtime=probe,provider_data=settings,
                                 provider_runtime_sha256=sha256(probe.read_bytes()).hexdigest(),
                                 provider_data_sha256=None)
            argv,identity=runner.runtime_args("physicell-1.14.2",args,folder,folder)
            self.assertEqual(identity,{
                "scope":"entrypoint-and-explicit-assets-not-transitive-runtime",
                "entrypoint_sha256":args.provider_runtime_sha256,
                "fixture_settings_sha256":sha256(settings.read_bytes()).hexdigest()})
            staged=argv[-1]
            settings.write_bytes(b"changed")
            self.assertNotEqual(staged.read_bytes(),settings.read_bytes())
            self.assertNotIn(str(folder),str(identity))



class BioGearsStage(unittest.TestCase):
    def test_biogears_sdk_stage_requires_all_objects_to_match_before_writing(self):
        from unittest.mock import patch
        assets=runner.load_fixed("_test_biogears_assets",
                                 HERE.parent/"tools/pulse-evaluation/biogears_assets.py")
        with tempfile.TemporaryDirectory() as work:
            folder=Path(work)
            source=folder/"sdk"
            source.mkdir()
            staged=folder/"staged"
            cases={name: name.encode() for name in assets.FIXED_LIBS}
            pins={name: sha256(value).hexdigest() for name,value in cases.items()}
            for name,value in cases.items():
                (source/name).write_bytes(value)
            (source/"ignored.so").write_bytes(b"untouched test bytes")
            with patch.object(assets,"FIXED_LIBS",pins):
                bad,=tuple(name for name in cases if "_cdm" in name)
                (source/bad).write_bytes(b"changed")
                with self.assertRaisesRegex(ValueError,"pinned bytes"):
                    assets.stage(source,staged)
                self.assertFalse(staged.exists())
                (source/bad).write_bytes(cases[bad])
                self.assertEqual(assets.stage(source,staged),assets.fingerprint())
                self.assertEqual({p.name:p.read_bytes() for p in staged.iterdir()},cases)

    def test_biogears_sdk_argument_is_never_used_for_another_engine_or_dry_run(self):
        args=SimpleNamespace(provider_runtime=Path("/not-present"),provider_data=None,
                            provider_runtime_sha256="0"*64,provider_data_sha256=None,
                            biogears_libdir=Path("/unavailable"),execute=False)
        with self.assertRaisesRegex(ValueError,"only be used"):
            runner.runtime_args("roadrunner-2.11.0",args,Path("/not-present"),Path("/not-present"))
        with self.assertRaisesRegex(ValueError,"explicit execute"):
            runner.run(args)


if __name__=="__main__":
    unittest.main()
