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


if __name__=="__main__":
    unittest.main()
