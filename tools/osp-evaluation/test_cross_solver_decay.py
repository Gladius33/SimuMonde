"""Conformance independently of both optional native solver binaries."""
import unittest
from cross_solver_decay_contract import COORDINATES_MS, SCHEMA, parse

REQUEST=SCHEMA+b"\nreference\t7\t0.25\nalternative\t7\t1.1\n"


class SharedEquationTests(unittest.TestCase):
    def test_shared_decay_maps_one_inert_coordinate_without_any_model_import(self):
        first, second = parse(REQUEST)
        self.assertIn(b'"initial_amount":7,"decay_coefficient":0.25', first.osp_request())
        self.assertIn(b"initial-inert-amount\t7\t0\n", second.road_request())
        self.assertEqual(len(COORDINATES_MS),21)
        grid=second.road_request().split(b"\n")[3:-1]
        self.assertEqual([int(line.rsplit(b"\t",1)[1]) for line in grid],list(COORDINATES_MS))
        for bad in [REQUEST.replace(b"7\t1.1",b"8\t1.1"),REQUEST.replace(b"1.1",b"0.2500"),
                    REQUEST.replace(b"1.1",b"4"),REQUEST.replace(b"0.25",b"2.5e-1"),
                    REQUEST+b"patient\texample\n",REQUEST.replace(b"reference",b"doctor")]:
            with self.assertRaises(ValueError):
                parse(bad)


if __name__=="__main__":
    unittest.main()
