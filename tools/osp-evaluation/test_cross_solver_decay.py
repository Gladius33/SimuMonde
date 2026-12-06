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


    def test_normalized_decay_verifier_checks_both_oracles_without_equating_receivers(self):
        import math
        from cross_solver_decay_verify import contrasts, verify_case
        def witnesses(case):
            A,k=float(case.amount),float(case.coefficient)
            t=[i/1000 for i in COORDINATES_MS]
            a=[A*math.exp(-k*x) for x in t]
            return {"times":t,"values":a}, [[x,y,A-y] for x,y in zip(t,a)]
        case,alt=parse(REQUEST)
        osp,road=witnesses(case)
        first=verify_case(case,osp,road)
        second=verify_case(alt,*witnesses(alt))
        self.assertEqual(first["compared_points"],21)
        self.assertFalse(first["receiver_mapping_established"])
        self.assertEqual(len(contrasts(first,second)["rows"]),21)
        road[-1][-1]+=0.01
        with self.assertRaises(ValueError):
            verify_case(case,osp,road)
        osp,road=witnesses(case)
        osp["times"][4]+=0.001
        with self.assertRaises(ValueError):
            verify_case(case,osp,road)


    def test_receipt_recomputes_all_claims_without_importing_or_invoking_native_solvers(self):
        from unittest.mock import patch
        from cross_solver_decay import receipt, verify
        from cross_solver_decay_verify import canonical
        from inert_exchange import parse as parse_road, reference
        with patch("cross_solver_decay.run_osp",side_effect=AssertionError), patch("cross_solver_decay.run_road",side_effect=AssertionError):
            data=[]
            for case in parse(REQUEST):
                grid=reference(parse_road(case.road_request()))
                data.append({"case":case.label,"road":[list(r) for r in grid],
                             "osp":{"times":[r[0] for r in grid],"values":[r[1] for r in grid]}})
            body=receipt(REQUEST,data)
            self.assertEqual(verify(canonical(body)),body)
            for field,value in (("clinical_validation",True),("authentic_native_origin_established",True),
                                ("state_coupling",True),("contrast",{}),("unexpected",1)):
                with self.assertRaises(ValueError):
                    verify(canonical({**body,field:value}))


if __name__=="__main__":
    unittest.main()
