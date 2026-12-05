import csv
from hashlib import sha256
from pathlib import Path
import runpy
import tempfile
import unittest
import xml.etree.ElementTree as ET
import zipfile

HERE = Path(__file__).parent
trace = runpy.run_path(str(HERE / "check-trace.py"))
probe = runpy.run_path(str(HERE / "run-component.py"))
comparison = runpy.run_path(str(HERE / "compare-component.py"))


def trace_rows(path, transport, changed_pressure=0.0, missing=None):
    prefix = trace["PREFIX"][transport]
    fields = ("time", *(prefix + x for x in trace["SIGNALS"]))
    with path.open("w", newline="", encoding="ascii") as f:
        out = csv.writer(f)
        out.writerow(fields)
        for i in range(251):
            if i != missing:
                inlet = 10.0 + i / 10
                out.writerow((i / 50, inlet + changed_pressure, inlet * trace["CONDUCTANCE"], inlet, 0))


def pinned_fixture(path, wrong_units=False):
    root = ET.Element("fmiModelDescription", fmiVersion="2.0", modelName=trace["MODEL"])
    ET.SubElement(root, "CoSimulation", modelIdentifier="test_component")
    variables = ET.SubElement(root, "ModelVariables")
    for field, unit in probe["EXPECTED_UNITS"].items():
        scalar = ET.SubElement(variables, "ScalarVariable", name=field)
        ET.SubElement(scalar, "Real", unit="bar" if wrong_units else unit)
    with zipfile.ZipFile(path, "w") as z:
        z.writestr("modelDescription.xml", ET.tostring(root))
        z.writestr("binaries/linux64/test_component.so", b"fixture, never executed")
    return sha256(path.read_bytes()).hexdigest()


class OptionalComponentTest(unittest.TestCase):
    def test_hash_and_exact_units_are_required_before_native_startup(self):
        with tempfile.TemporaryDirectory() as work:
            a = Path(work) / "a.fmu"
            copy = Path(work) / "copy.fmu"
            digest = pinned_fixture(a)
            probe["copy_and_inspect"](a, copy, digest)
            self.assertEqual(copy.read_bytes(), a.read_bytes())
            with self.assertRaisesRegex(ValueError, "artifact-not-trusted"):
                probe["copy_and_inspect"](a, copy, "0" * 64)
            digest = pinned_fixture(a, wrong_units=True)
            with self.assertRaisesRegex(ValueError, "unexpected-component-units"):
                probe["copy_and_inspect"](a, copy, digest)

    def test_comparison_requires_complete_shared_grid_and_bounds(self):
        with tempfile.TemporaryDirectory() as work:
            a, b = [Path(work) / key for key in ("direct.csv", "fmi.csv")]
            trace_rows(a, "direct")
            trace_rows(b, "fmi2-cs", 0.25)
            proof = comparison["compare"](a, b)
            self.assertEqual(proof["common_grid_points"], 251)
            self.assertEqual(proof["max_pressure_difference_Pa"], 0.25)
            self.assertFalse(proof["providers_coupled"])
            trace_rows(b, "fmi2-cs", 2)
            with self.assertRaisesRegex(ValueError, "out-of-regression-bounds"):
                comparison["compare"](a, b)
            trace_rows(b, "fmi2-cs", missing=50)
            with self.assertRaisesRegex(ValueError, "incomplete-trace"):
                comparison["compare"](a, b)

    def test_no_header_only_nonfinite_or_inconsistent_trace_is_evidence(self):
        with tempfile.TemporaryDirectory() as work:
            path = Path(work) / "trace.csv"
            trace_rows(path, "direct")
            rows = path.read_text().splitlines()
            path.write_text(rows[0] + "\n")
            with self.assertRaisesRegex(ValueError, "incomplete-trace"):
                trace["check_trace"](path, "direct")
            row = rows[1].split(",")
            row[2] = "nan"
            path.write_text("\n".join([rows[0], ",".join(row), *rows[2:]]) + "\n")
            with self.assertRaisesRegex(ValueError, "nonfinite-trace"):
                trace["check_trace"](path, "direct")
            row[2] = "0.001"
            path.write_text("\n".join([rows[0], ",".join(row), *rows[2:]]) + "\n")
            with self.assertRaisesRegex(ValueError, "conductor-equation-mismatch"):
                trace["check_trace"](path, "direct")


if __name__ == "__main__":
    unittest.main()
