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
