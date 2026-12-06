"""Portable projection tests for the one fixed Modelica reference."""
import xml.etree.ElementTree as ET
import unittest
from project_trace import MODEL, PREFIX, SIGNALS, direct_outlet, write_projection

XML=f"""<fmiModelDescription modelName="{MODEL}"><ModelVariables>
<ScalarVariable name="resistance.q_out.p" alias="alias" aliasVariable="veins.pressure_start"><Real unit="Pa"/></ScalarVariable>
<ScalarVariable name="veins.pressure_start" variability="parameter" alias="noAlias" isValueChangeable="false"><Real fixed="true" unit="Pa"/></ScalarVariable>
</ModelVariables></fmiModelDescription>""".encode("ascii")


class Projection(unittest.TestCase):
    def test_native_fmu_projection_refuses_mixed_or_duplicate_namespaces(self):
        headers=["time",*SIGNALS]
        raw=(",".join(headers)+"\n0,1,2,3,4\n").encode("ascii")
        out=write_projection(raw,"fmi2-cs")
        self.assertIn(PREFIX.encode()+b"pressureMeasure.pressure",out)
        raw=(",".join([*headers,PREFIX+SIGNALS[0]])+"\n0,1,2,3,4,5\n").encode("ascii")
        with self.assertRaisesRegex(ValueError,"mixed"):
            write_projection(raw,"fmi2-cs")

    def test_direct_outlet_is_bound_to_runtime_fixed_parameter_without_nominal_fallback(self):
        outlet=direct_outlet(XML,b"time=5,veins.pressure_start=101325\n")
        raw=(",".join(["time",*SIGNALS[:-1]])+"\n0,1,2,3\n").encode("ascii")
        self.assertIn(b",101325\n",write_projection(raw,"direct",outlet))
        for corrupt in (XML.replace(b'unit="Pa"',b'unit="bar"'),XML.replace(b'fixed="true"',b'fixed="false"')):
            with self.assertRaises(ValueError):
                direct_outlet(corrupt,b"time=5,veins.pressure_start=101325\n")
        with self.assertRaises(ValueError):
            direct_outlet(XML,b"time=5,resistance.q_out.p=101325\n")
        with self.assertRaises(ET.ParseError):
            direct_outlet(b"<fmi",b"time=5,veins.pressure_start=101325\n")


if __name__=="__main__":
    unittest.main()
