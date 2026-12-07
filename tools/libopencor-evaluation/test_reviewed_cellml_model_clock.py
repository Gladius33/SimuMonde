import unittest

import reviewed_cellml_volume as volume
from test_reviewed_cellml_volume import model


def minutes():
    return model(clock="minute").replace(
        b"<component", b'<units name="minute"><unit units="second" multiplier="60"/></units><component'
    )


class ExplicitClock(unittest.TestCase):
    def test_selected_model_clock_binds_literal_second_or_exact_sixty_second_minute(self):
        capture={"entry":"tank.cellml"}
        channel={"state":"reservoir/v","unit":"l","scale":1,"lower":0,"upper":5}
        def verify(raw, unit):
            return volume.verify_observables(capture,{"tank.cellml":raw},[channel],model_clock=unit)
        self.assertEqual(verify(model(),"second"),1)
        self.assertEqual(verify(minutes(),"minute"),60)
        for raw,unit in (
            (minutes(),"second"),(model(),"minute"),
            (minutes().replace(b'multiplier="60"',b'multiplier="0.016"'),"minute"),
            (minutes().replace(b'multiplier="60"',b'multiplier="1"'),"minute"),
            (minutes().replace(b' multiplier="60"',b' prefix="milli" multiplier="60"'),"minute"),
        ):
            with self.assertRaises(ValueError):
                verify(raw,unit)
