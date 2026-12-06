"""Pure portable verifier tests; these synthetic receipts are not native evidence."""
import json
import unittest

from native_transport_worker import STATE_IDS, OBSERVER_IDS, SAMPLE_COUNT
from transport_reference import canonical, evaluate, sha
from verify_transport_reference import encoded, receipt_from_outputs, verify_receipt


def small_fixture():
    dates=sorted([1440*i/239 for i in range(240)]+[10])
    inventory=[26.5 if t<=10 else 36.5 for t in dates]
    return {"dates":dates, "states":{str(key):inventory if key==3 else [0.] for key in STATE_IDS},
            "observers":{str(key):[x*.5 for x in inventory] if key==7 else [0.] for key in OBSERVER_IDS},
            "tolerances_reduced":False}


class TransportEvidence(unittest.TestCase):
    def test_native_transport_receipt_checks_the_event_grid_all_quantities_and_runtime_identity(self):
        raw=canonical(small_fixture())
        both=receipt_from_outputs({"case-01":raw,"case-02":raw})
        report=verify_receipt(both)
        self.assertEqual(report["mass_rows_checked"],SAMPLE_COUNT)
        self.assertEqual(report["observer_rows_checked"],SAMPLE_COUNT)
        self.assertEqual(report["max_mass_residual_model_units"],0)
        self.assertEqual(report["max_observer_residual_model_units"],0)
        self.assertTrue(report["event_boundary_sample_is_pre_event"])
        self.assertEqual(report["time_unit"],"native-model-time-unspecified")
        forged=json.loads(both)
        forged["source"]["revision"]="0"*40
        with self.assertRaises(ValueError):
            verify_receipt(canonical(forged))
        changed=small_fixture()
        changed["observers"]["36"]=[1.]
        with self.assertRaises(ValueError):
            receipt_from_outputs({"case-01":raw,"case-02":canonical(changed)})

    def test_transport_reference_refuses_rehashed_impossible_or_incomplete_traces(self):
        valid=receipt_from_outputs({key:canonical(small_fixture()) for key in ("case-01","case-02")})
        for group, where, value in (
            ("states","3",[36.5]*SAMPLE_COUNT),
            ("states","3",[True]*SAMPLE_COUNT),
            ("observers","3",[0.]),     # Extra ID is not a supported observer.
            ("observers","7",[0.]),
        ):
            changed=small_fixture()
            changed[group][where]=value
            bad=canonical(changed)
            record=json.loads(valid)
            record.update(trace_base64=encoded(bad),trace_sha256=sha(bad))
            with self.assertRaises(ValueError):
                verify_receipt(canonical(record))
        wrong_grid=small_fixture()
        wrong_grid["dates"][2]=10.125
        with self.assertRaises(ValueError):
            evaluate(canonical(wrong_grid))


if __name__=="__main__":
    unittest.main()
