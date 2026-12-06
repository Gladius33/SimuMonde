"""Portable identity tests without importing FMPy or loading the native component."""
from pathlib import Path
import runpy
import unittest

worker=runpy.run_path(str(Path(__file__).with_name("windkessel-local-worker.py")))
parse=worker["parse"]
wire=worker["wire"]
CLAIM=worker["REQUEST"]+b"\nsetting\tknown-phase\n"


class WorkerWire(unittest.TestCase):
    def test_windkessel_worker_refuses_arbitrary_model_or_unmeasured_reference_mode(self):
        self.assertEqual(parse(CLAIM),b"known-phase")
        self.assertEqual(parse(CLAIM.replace(b"known-phase",b"uniform-fine")),b"uniform-fine")
        for changed in (CLAIM+b"generic\tvalue\n",CLAIM.replace(b"known-phase",b"default"),
                        CLAIM.replace(b"known-phase",b"clinical-profile")):
            with self.assertRaises(ValueError):
                parse(changed)

    def test_windkessel_worker_preserves_exact_observation_grid_and_native_call_count(self):
        data=[[i/50,1,0,101325,101325] for i in range(251)]
        result=wire(b"known-phase","a"*64,data,5034)
        self.assertEqual(result.splitlines()[-1],b"complete\t251\tno-patient-treatment-or-outcomes")
        with self.assertRaises(ValueError):
            wire(b"known-phase","a"*64,data,5000)
        data[4][0]+=0.01
        with self.assertRaises(ValueError):
            wire(b"known-phase","a"*64,data,5034)


if __name__=="__main__":
    unittest.main()
