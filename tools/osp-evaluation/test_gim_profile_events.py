"""Portable checks of pairing and source-backed isolation, without model assets."""
import json
import unittest
from unittest.mock import patch as fake

from gim_profile_event import ACTIVE_ID, PROTOCOL, digest, patch, verify_arm
from gim_sealed_reference import OBSERVERS, POINTS, UNIT
from run_gim_profile_events import CASES, main, pairs, proof_wire, quantitative_profile_event


def fixture():
    tags = "".join(f'<P id="{i}" path="x{i}|ProtocolSchemaItem|Active" value="0"/>'
                   for i in range(16))
    return (f'<Simulation><ParameterList>{tags}'
            f'<P id="{ACTIVE_ID}" path="{PROTOCOL}Active" value="0"/>'
            f'<P id="28244" path="{PROTOCOL}Start time" value="0" unit="min"/>'
            '</ParameterList></Simulation>').encode()


def trace(base, post):
    return json.dumps({"times": list(range(POINTS)), "tolerance_reduced": False,
                       "observed": {k: {"unit": UNIT, "data": [base] + [post] * (POINTS - 1)}
                                    for k in OBSERVERS}}).encode()


class ProfileEvents(unittest.TestCase):
    def test_only_exact_reversible_arm_for_that_profile(self):
        stock = fixture()
        event = patch(stock, True)
        self.assertEqual(patch(event, False), stock)
        with fake("gim_profile_event.OVERLAY_PINS", {"Healthy": digest(stock), "T1DM": "x"}):
            verify_arm(stock, "Healthy", "control")
            verify_arm(event, "Healthy", "event")
            for wrong, profile, arm in [(event, "T1DM", "event"), (event, "Healthy", "control"),
                                        (stock, "Healthy", "event")]:
                with self.assertRaises(ValueError):
                    verify_arm(wrong, profile, arm)

    def test_extra_active_flag_and_non_event_mutation_are_refused(self):
        stock = fixture()
        event = patch(stock, True)
        with fake("gim_profile_event.OVERLAY_PINS", {"Healthy": digest(stock)}):
            for wrong in [event.replace(b'id="0" path="x0|ProtocolSchemaItem|Active" value="0"',
                                        b'id="0" path="x0|ProtocolSchemaItem|Active" value="1"'),
                          event.replace(b"</Simulation>", b"<Extra/></Simulation>"),
                          event.replace(b'unit="min"', b'unit="s"')]:
                with self.assertRaises(ValueError):
                    verify_arm(wrong, "Healthy", "event")
            with self.assertRaises(ValueError):
                patch(event, True)

    def test_cross_profile_baseline_difference_is_not_an_event_interaction(self):
        raw = dict(zip(CASES, (trace(2, 2), trace(2, 3), trace(5, 5), trace(5, 6)), strict=True))
        paired, contrast = pairs(raw)
        self.assertEqual(set(contrast.values()), {0})
        self.assertEqual(set(paired["T1DM"]["nonzero_event_minus_control_points"].values()), {300})
        raw["T1DM", "event"] = trace(5, 7)
        self.assertEqual(set(pairs(raw)[1].values()), {300})

    def test_quantified_factorial_contrast_does_not_count_baseline_gap(self):
        raw = dict(zip(CASES, (trace(2, 2), trace(2, 4), trace(5, 5), trace(5, 6)), strict=True))
        out = quantitative_profile_event(raw)
        self.assertEqual(out["within_profile_sign"], "event-minus-control")
        self.assertEqual(out["sample_unit"], "umol/L")
        for k in OBSERVERS:
            self.assertEqual(out["within_profile"]["Healthy"][k]["final"]["difference"], 2)
            effect = out["difference_of_differences"][k]
            self.assertEqual(effect["minimum"], {"minute": 1, "difference": -1})
            self.assertEqual(effect["maximum"], {"minute": 0, "difference": 0})
            self.assertEqual(effect["linear_grid_area"],
                             {"above_zero": 0.0, "below_zero_magnitude": 299.5,
                              "signed_net": -299.5})

    def test_window_keeps_absolute_minutes_and_trims_area_without_rebasing(self):
        raw = dict(zip(CASES, (trace(2, 2), trace(2, 4), trace(5, 5), trace(5, 6)), strict=True))
        out = quantitative_profile_event(raw, (12, 14))
        self.assertEqual(out["window"], {"start_minute": 12, "end_minute": 14, "samples": 3})
        self.assertEqual(out["difference_of_differences"]["glucose"],
                         {"minimum": {"minute": 12, "difference": -1},
                          "maximum": {"minute": 12, "difference": -1},
                          "final": {"minute": 14, "difference": -1},
                          "linear_grid_area": {"above_zero": 0.0, "below_zero_magnitude": 2.0,
                                               "signed_net": -2.0}})
        for window in ((1, 1), (-1, 100), (100, 99), (1, 301), (False, 1), (1, 5.0)):
            with self.subTest(window=window), self.assertRaises(ValueError):
                quantitative_profile_event(raw, window)

    def test_misaligned_initial_state_or_missing_arm_fails_closed(self):
        raw = {case: trace(1, 2) for case in CASES}
        raw["T1DM", "event"] = trace(2, 2)
        with self.assertRaises(ValueError):
            pairs(raw)
        del raw["T1DM", "event"]
        with self.assertRaises(ValueError):
            pairs(raw)

    def test_operator_window_is_opt_in_and_bad_input_fails_before_runtime(self):
        opts = ["runner"]
        for key in ("model-reference", "parameter-table", "runtime-archive"):
            opts += ["--operator-" + key, "synthetic-path"]
        module = "run_gim_profile_events"
        for extra in (["--numerical-summary-window", "20", "20"],
                      ["--numerical-summary-window", "019", "99"],
                      ["--numerical-summary-window", "12", "400"],
                      ["--numerical-summary-window", "12", "99", "--proof-wire"]):
            with fake("sys.argv", opts + extra), fake("sys.platform", "linux"), fake(module + ".run") as call:
                with fake("sys.stderr"), self.assertRaises(SystemExit) as exc:
                    main()
                self.assertEqual(exc.exception.code, 2)
                call.assert_not_called()
        for extra, window in (([], None), (["--numerical-summary-window", "12", "99"], [12, 99])):
            with fake("sys.argv", opts + extra), fake("sys.platform", "linux"):
                with fake("sys.stdout"), fake(module + ".run", return_value={}) as call:
                    main()
                self.assertEqual(call.call_args.kwargs["window"], window)
        with self.assertRaises(ValueError):
            proof_wire({"schema": "simumonde-gim-source-profile-event-window-summary-v1"})


if __name__ == "__main__":
    unittest.main()
