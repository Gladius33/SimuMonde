import unittest

from audit_local_cellml_bundle import verify_implicit_seconds


def ode(unit="second", model_version="2.0"):
    return (f'<model xmlns="http://www.cellml.org/cellml/{model_version}#" name="model">'
            f'<component name="one"><variable name="t" units="{unit}"/><variable name="v" units="dimensionless"/>'
            '<math xmlns="http://www.w3.org/1998/Math/MathML"><apply><eq/><apply><diff/>'
            '<bvar><ci>t</ci></bvar><ci>v</ci></apply><ci>v</ci></apply></math>'
            '</component></model>').encode()


class PhysicalClockContract(unittest.TestCase):
    def test_generic_cellml_clock_checks_every_bound_variable_for_literal_seconds(self):
        verify_implicit_seconds({"main.cellml":ode(),"imported.cellml":ode(model_version="1.1")})
        for trees in (
            {"main.cellml":ode("minute")},
            {"main.cellml":ode(),"foreign.cellml":ode("millisecond",model_version="1.1")},
            {"main.cellml":ode().replace(b"units=\"second\"",b"units=\"dimensionless\"")},
            {"main.cellml":ode().replace(b"<bvar><ci>t</ci></bvar>",b"<bvar><ci>absent</ci></bvar>")},
            {"main.cellml":ode().replace(b"</model>",b'<units name="second"><unit units="second"/></units></model>')},
            {"main.cellml":ode().replace(b"<diff/>",b"<plus/>")},
        ):
            with self.assertRaises(ValueError):
                verify_implicit_seconds(trees)
