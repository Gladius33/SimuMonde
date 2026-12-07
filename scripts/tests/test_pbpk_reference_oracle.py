"""Standard-library refusals and typed arithmetic for the optional numerical oracle."""

from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET


DIRECTORY = Path(__file__).resolve().parents[2] / "tools" / "pbpk-reference-oracle"
CORE = runpy.run_path(str(DIRECTORY / "numerical_core.py"))
M = CORE["M"].strip("{}")


class IndependentPbpkOracleTests(unittest.TestCase):
    def test_pbpk_oracle_never_evaluates_unpinned_model_or_stochastic_math(self):
        for raw in (b"<sbml/>", b"", b"<!DOCTYPE sbml><sbml/>"):
            with self.assertRaisesRegex(ValueError, "model bytes differ"):
                CORE["deterministic_benchmark"](raw)
        for math in ("<csymbol/>", "<apply><root/><cn>4</cn></apply>",
                     "<apply><power/><cn>4</cn></apply>", "<cn>NaN</cn>",
                     "<apply><times/><ci>__import__('os')</ci><cn>2</cn></apply>"):
            with self.assertRaises(ValueError):
                CORE["math_node"](ET.fromstring(f'<row xmlns="{M}">{math}</row>')[0])

    def test_pbpk_oracle_math_preserves_sign_parentheses_and_scientific_notation(self):
        expr = ET.fromstring(f'<apply xmlns="{M}"><minus/><apply><times/><ci>x</ci>'
                             '<cn type="e-notation">2<sep/>-2</cn></apply>'
                             '<apply><plus/><cn>1</cn><cn>2</cn></apply></apply>')
        calculation = CORE["math_node"](expr)
        self.assertAlmostEqual(calculation({"x": 200}.__getitem__), 1.0)

    def test_pbpk_oracle_bad_receipt_refused_before_any_native_solver_output(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            request, receipt = root / "request", root / "receipt"
            request.write_bytes(b"simumonde-pbpk-reference-pair-v1\nreference-circulation-permille\t940\n"
                                b"alternate-circulation-permille\t1060\n")
            receipt.write_bytes(b"{}\n")
            env_args = (sys.executable, "-B", str(DIRECTORY / "compare_native.py"))
            result = subprocess.run(env_args + ("--model", str(root / "absent"),
                                    "--receipt", str(receipt), "--request", str(request),
                                    "--kit-sha256", "a" * 64, "--expect-revision", "c" * 40,
                                    "--receipt-sha256", "b" * 64),
                                    capture_output=True, timeout=15, check=False)
            self.assertEqual(result.returncode, 2)
            self.assertEqual(result.stdout, b"")
            self.assertIn(b"receipt digest mismatch", result.stderr)
