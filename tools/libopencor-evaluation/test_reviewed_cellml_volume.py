import unittest

import reviewed_cellml_volume as volume


def model(unit="litre"):
    return ('<model xmlns="http://www.cellml.org/cellml/2.0#" name="tank">'
            f'<component name="reservoir"><variable name="v" units="{unit}" initial_value="0.5"/></component>'
            '</model>').encode()


class DirectLitre(unittest.TestCase):
    def test_strict_volume_refuses_aliases_conversions_negative_bounds_or_nested_selectors(self):
        channel={"state":"reservoir/v","unit":"l","scale":1,"lower":0,"upper":5}
        cap={"entry":"tank.cellml"}
        volume.verify_observables(cap, {"tank.cellml": model()}, [channel])
        for bad in (
            channel|{"scale":0.001}, channel|{"lower":-1}, channel|{"upper":2001},
            channel|{"unit":"pa"},channel|{"state":"root/reservoir/v"},
        ):
            with self.assertRaises(ValueError):
                volume.verify_observables(cap, {"tank.cellml":model()},[bad])
        for other in (model("liter"),model("millilitre"),model("dimensionless")):
            with self.assertRaises(ValueError):
                volume.verify_observables(cap,{"tank.cellml":other},[channel])
        with self.assertRaises(ValueError):
            volume.verify_observables(cap,{"tank.cellml":model(),"extra.cellml":model()},[channel])

    def test_strict_volume_initial_setting_checks_exact_builtin_unit_and_nonnegative_bounds(self):
        import reviewed_cellml_initial as initial
        profile={"initial":{"starting":{"component":"reservoir","variable":"v","unit":"l",
                                       "cellml_units":"litre","min_micros":0,"max_micros":1_000_000}}}
        acceptable=initial.prepare(profile,{"starting":("l",900000)},{"entry":"tank.cellml"},
                                   {"tank.cellml":model()})
        self.assertEqual(acceptable,[("starting","l",900000,"reservoir","v","0.900000")])
        for bad in (model("liter"),model("millilitre"),model("dimensionless")):
            with self.assertRaises(ValueError):
                initial.prepare(profile,{"starting":("l",900000)},{"entry":"tank.cellml"},{"tank.cellml":bad})
        for raw in ("starting\tl\t-1","starting\tl\t2000000001","starting\tml\t900000"):
            with self.assertRaises(ValueError):
                initial.setting(raw,{})
