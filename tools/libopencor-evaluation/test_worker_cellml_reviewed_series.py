"""Only the portable capture contract, not execution of external native code."""
import hashlib
import json
import unittest

import worker_cellml_reviewed_series_stdio as worker


class ReviewedSeriesProfile(unittest.TestCase):
    def profile(self):
        return {"schema":worker.PROFILE,"scope":worker.SCOPE,"snapshot_sha256":"a"*64,
                "capture_pins_sha256":"b"*64,"max_horizon_ms":2000,
                "channels":{"vessel-volume":{"state":"vessel/V","unit":"l","scale":.001,
                                             "lower":0.0,"upper":6.0,"max_solver_difference":1e-5}}}

    def format(self, profile):
        raw=json.dumps(profile,ensure_ascii=True).encode()
        digest=hashlib.sha256(raw).hexdigest()
        body=f"{worker.REQUEST}\nreviewed-profile-sha256\t{digest}\ngrid-ms\t100\t5\nobserve\tvessel-volume\tl\n".encode()
        return raw,digest,body

    def test_reviewed_native_profile_requires_exact_pins_selected_units_and_independent_envelope(self):
        profile=self.profile()
        raw,digest,body=self.format(profile)
        req=worker.request(body)
        self.assertEqual(worker.reviewed_profile(raw,digest,req),profile)
        with self.assertRaises(ValueError):
            worker.reviewed_profile(raw,"b"*64,req)
        with self.assertRaises(ValueError):
            worker.reviewed_profile(raw,digest,worker.request(body.replace(b"volume\tl",b"volume\tpa")))
        with self.assertRaises(ValueError):
            worker.reviewed_profile(raw,digest,worker.request(body.replace(b"100\t5",b"100\t30")))
        with self.assertRaises(ValueError):
            worker.request(body+b"patient-mass\t80\n")

    def test_reviewed_native_profile_refuses_wrong_scope_duplicate_paths_and_invalid_bounds(self):
        changes=[("scale",True),("unit",[]),("lower",1e12),("max_solver_difference",0.0),
                 ("state","https://example.invalid"),("upper",float("inf"))]
        for field,value in changes:
            profile=self.profile()
            profile["channels"]["vessel-volume"][field]=value
            raw,digest,body=self.format(profile)
            with self.subTest(field=field):
                with self.assertRaises(ValueError):
                    worker.reviewed_profile(raw,digest,worker.request(body))
        for profile in (self.profile()|{"scope":"clinical"},
                        self.profile()|{"channels":self.profile()["channels"] |
                      {"another":self.profile()["channels"]["vessel-volume"]}}):
            raw,digest,body=self.format(profile)
            with self.assertRaises(ValueError):
                worker.reviewed_profile(raw,digest,worker.request(body))
