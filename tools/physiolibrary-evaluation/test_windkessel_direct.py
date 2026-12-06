"""Portable fixed direct wire tests; no generated executable or FMI artifact is loaded."""
from pathlib import Path
import runpy
import unittest
from unittest.mock import patch
from test_diagnose_projection import trace

wire=runpy.run_path(str(Path(__file__).with_name("windkessel-direct-wire.py")))
project=wire["project"]


class DirectWire(unittest.TestCase):
    def test_windkessel_direct_wire_binds_both_digests_and_refuses_missing_fixed_time(self):
        raw=trace(0.02)
        a,b="a"*64,"b"*64
        result=project(raw,a,b).decode("ascii").splitlines()
        self.assertIn(f"\t{a}\t{b}\t",result[0])
        self.assertEqual(len(result),254)
        self.assertTrue(result[-2].startswith("sample\t5000\t"))
        with self.assertRaisesRegex(ValueError,"complete fixed grid"):
            project(raw.replace(b"0.200,",b"0.201,"),a,b)

    def test_windkessel_direct_wire_refuses_different_transport_artifact_before_projection(self):
        run=wire["run"]
        with patch.dict(run.__globals__,check=lambda *a:{"artifact_sha256":{"Windkessel_4element.fmu":"c"*64}}):
            with self.assertRaisesRegex(ValueError,"does not correspond"):
                run(Path("/not-opened"),"a"*64,"b"*64)


if __name__=="__main__":
    unittest.main()
