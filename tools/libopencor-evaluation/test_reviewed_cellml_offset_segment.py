"""Absolute chosen start and operator clock bounds, without executing a vendor."""
import hashlib
import json
import unittest

import worker_cellml_reviewed_series_stdio as worker


class OffsetProfile(unittest.TestCase):
    def profile(self):
        return {"schema":worker.SEGMENT_PROFILE,"scope":worker.SCOPE,"snapshot_sha256":"a"*64,
                "capture_pins_sha256":"b"*64,"max_horizon_ms":2000,
                "clock":{"min_start_ms":1000,"max_end_ms":2000},
                "channels":{"output":{"state":"arc/x","unit":"dimensionless","scale":1.0,
                                      "lower":0.0,"upper":10.0,"max_solver_difference":1e-6}},
                "initial":{"x":{"component":"arc","variable":"x","unit":"dimensionless",
                      "cellml_units":"dimensionless","min_micros":0,"max_micros":1000000}}}

    def formatted(self, profile=None, start=1000):
        raw=json.dumps(profile or self.profile(),ensure_ascii=True).encode()
        digest=hashlib.sha256(raw).hexdigest()
        body=(f"{worker.SEGMENT_REQUEST}\nreviewed-profile-sha256\t{digest}\nsegment-start-ms\t{start}\n"
              "grid-ms\t100\t5\ninitial-micro\tx\tdimensionless\t900000\nobserve\toutput\tdimensionless\n").encode()
        return raw,digest,body

    def test_explicit_offset_segment_only_accepts_a_separately_reviewed_clock_window(self):
        raw,digest,body=self.formatted()
        req=worker.request(body)
        self.assertEqual(req[5],1000)
        self.assertEqual(worker.reviewed_profile(raw,digest,req),self.profile())
        for begin in (999,1501):
            raw,digest,doc=self.formatted(start=begin)
            with self.assertRaises(ValueError):
                worker.reviewed_profile(raw,digest,worker.request(doc))
        for window in ({"min_start_ms":True,"max_end_ms":2000},{"min_start_ms":1000,"max_end_ms":60001},
                       {"min_start_ms":0,"max_end_ms":2000}):
            raw,digest,doc=self.formatted(profile=self.profile()|{"clock":window})
            with self.assertRaises(ValueError):
                worker.reviewed_profile(raw,digest,worker.request(doc))

    def test_offset_segment_cannot_fallback_into_implicit_time_zero_or_another_scope(self):
        raw,digest,body=self.formatted()
        for bad in (body.replace(b"1000\n",b"01000\n"),body.replace(b"1000\n",b"0\n"),
                    body.replace(b"1000\n",b"59999\n"),body.replace(worker.SEGMENT_REQUEST.encode(),worker.initial.SCHEMA.encode()),
                    body.replace(b"segment-start-ms\t1000\n",b""),body.replace(b"initial-micro\tx\tdimensionless\t900000\n",b"")):
            with self.assertRaises(ValueError):
                worker.request(bad)
        raw,digest,body=self.formatted(profile=self.profile()|{"schema":worker.initial.PROFILE})
        with self.assertRaises(ValueError):
            worker.reviewed_profile(raw,digest,worker.request(body))
