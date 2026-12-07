"""Model declarations are authenticated elsewhere; this only validates selectors."""
import unittest
import reviewed_cellml_initial as initial


def declared_model():
    ns="http://www.cellml.org/cellml/2.0#"
    return (f'<model xmlns="{ns}" name="authored"><units name="inverse_time"><unit units="second" exponent="-1"/></units>'
            '<component name="exchange"><variable name="source" units="dimensionless" initial_value="0.940"/>'
            '<variable name="rate" units="inverse_time" initial_value="0.4"/></component></model>').encode()


class InitialPhysicalProfile(unittest.TestCase):
    def profile(self):
        return {"initial":{
            "start-source":{"component":"exchange","variable":"source","unit":"dimensionless",
                            "cellml_units":"dimensionless","min_micros":0,"max_micros":1_000_000},
            "rate":{"component":"exchange","variable":"rate","unit":"per-sec",
                    "cellml_units":"inverse_time","min_micros":1,"max_micros":1_000_000},
        }}

    def prepare(self, profile=None, requested=None, document=None):
        return initial.prepare(profile or self.profile(),requested or {
            "rate":("per-sec",500000),"start-source":("dimensionless",125001)},
            {"entry":"model.cellml"},{"model.cellml":document or declared_model()})

    def test_exact_initial_target_validation_resolves_units_and_coordinates_without_a_solver(self):
        self.assertEqual(self.prepare(),[
            ("rate","per-sec",500000,"exchange","rate","0.500000"),
            ("start-source","dimensionless",125001,"exchange","source","0.125001"),
        ])
        self.assertEqual(initial.fixed_decimal(-1),"-0.000001")
        for raw in ("new\tdimensionless\t-0","new\tng\t125","new\tdimensionless\t2000000001",
                    "new\tdimensionless\t009","new\tdimensionless\t1.5"):
            with self.assertRaises(ValueError):
                initial.setting(raw,{})

    def test_exact_initial_target_refuses_imports_ambiguous_names_converted_units_and_references(self):
        for raw in (
            declared_model().replace(b'name="exchange"',b'name="renamed"'),
            declared_model().replace(b'initial_value="0.940"',b'initial_value="reference"'),
            declared_model().replace(b'initial_value="0.940"',b'initial_value="2.000"'),
            declared_model().replace(b'exponent="-1"',b'exponent="-1" multiplier="60"'),
            declared_model().replace(b'</component>',b'<variable name="source" units="dimensionless" initial_value="0"/></component>'),
            declared_model().replace(b'</model>',b'<import xmlns:xlink="http://www.w3.org/1999/xlink" xlink:href="other.cellml"/></model>'),
        ):
            with self.subTest(raw=raw):
                with self.assertRaises(ValueError):
                    self.prepare(document=raw)
        profile=self.profile()
        profile["initial"]["again"]=profile["initial"]["rate"].copy()
        with self.assertRaises(ValueError):
            self.prepare(profile)
        with self.assertRaises(ValueError):
            self.prepare(requested={"start-source":("per-sec",125000)})
        with self.assertRaises(ValueError):
            initial.prepare(self.profile(),{"rate":("per-sec",400000)},
                            {"entry":"model.cellml"},{"model.cellml":declared_model(),"extra.cellml":declared_model()})
