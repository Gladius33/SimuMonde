"""Portable mathematical evidence checks, using no vendor executable."""
import unittest
from scalar_diffusion_verify import Case, HEADER, SCHEMA, STEPS, exact, parse, verify

REQUEST=SCHEMA+b"\nmode\t1\ncoefficient-milli\t250\n"


def wire(steps):
    return b"\n".join([HEADER,b"mode\t1",b"coefficient-milli\t250"]+
                      [("\t".join(["row",str(step),*map(lambda a:f"{a:.17f}",values)])).encode("ascii")
                       for step,values in zip(STEPS,steps,strict=True)]
                      +[b"complete\t4\t8\tnot-a-biological-model"])+b"\n"


class ScalarDiffusion(unittest.TestCase):
    def test_reflecting_spectrum_checks_every_cell_and_rejects_inventory_preserving_wrong_shape(self):
        analytic=exact(Case(1,250))
        result=verify(REQUEST,wire(analytic))
        self.assertEqual(result["compared_values"],32)
        self.assertFalse(result["contains_cells"])
        self.assertFalse(result["clinical_validation"])
        analytic[-1][2]+=0.01
        analytic[-1][3]-=0.01
        with self.assertRaisesRegex(ValueError,"fails discrete eigenmode"):
            verify(REQUEST,wire(analytic))

    def test_scalar_wire_rejects_extra_controls_and_forged_grid(self):
        with self.assertRaises(ValueError):
            parse(REQUEST+b"extra\tfield\n")
        with self.assertRaises(ValueError):
            parse(REQUEST.replace(b"mode\t1",b"mode\t1\0hidden"))
        out=wire(exact(Case(1,250)))
        for broken in (out.replace(b"row\t4",b"row\t5"),
                       out.replace(b"1.14.2",b"1.14.3"),
                       out.replace(b"not-a-biological-model",b"clinical"),
                       out[:-1]):
            with self.assertRaises(ValueError):
                verify(REQUEST,broken)


if __name__=="__main__":
    unittest.main()
