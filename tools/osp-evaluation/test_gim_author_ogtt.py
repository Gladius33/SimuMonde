"""Portable checks of author GIM schedule framing and restricted literal transfer."""
from dataclasses import replace
import unittest
from unittest.mock import patch

from gim_author_ogtt import SCENARIO_END, SETTLING_END, _horizon, _mark_for_capture
from gim_warm_state import Plan, seed, set_literal
from run_gim_author_ogtt import READOUTS, contrast, main, paired_proof_wire, quantify

FRAME = (b"<X><S><StartTime>0</StartTime><EndTime>300</EndTime>"
         b"<NumberOfTimePoints>301</NumberOfTimePoints></S></X>")


class AuthorOgttFraming(unittest.TestCase):
    def test_exact_minute_grids_for_both_phases(self):
        for end in (SETTLING_END, SCENARIO_END):
            with self.subTest(end=end):
                result = _horizon(FRAME, end)
                self.assertIn(f"<EndTime>{end}</EndTime>".encode(), result)
                self.assertIn(f"<NumberOfTimePoints>{end + 1}</NumberOfTimePoints>".encode(), result)
                self.assertIn(b"<StartTime>0</StartTime>", result)

    def test_horizon_rejects_mismatched_or_duplicate_time_controls(self):
        for original in (FRAME.replace(b">300<", b">301<"),
                         FRAME.replace(b"</S>", b"<EndTime>300</EndTime></S>"),
                         FRAME.replace(b">0<", b">1<")):
            with self.subTest(original=original):
                with self.assertRaises(ValueError):
                    _horizon(original, SETTLING_END)
        with self.assertRaises(ValueError):
            _horizon(FRAME, 1550)

    def test_literally_captured_states_do_not_mutate_formula_states(self):
        model = (b'<X><VariableList><V id="10" value="0" persistable="0"/>'
                 b'<V id="11" initialValueFormulaId="12" persistable="0"/>'
                 b'</VariableList></X>')
        states = {10: (True, "state", "unit")}
        plan = Plan(model, states, frozenset({11}))
        edit = set_literal(model, plan.literal, _mark_for_capture)
        self.assertIn(b'id="10" value="0" persistable="1"', edit)
        self.assertIn(b'id="11" initialValueFormulaId="12" persistable="0"', edit)
        reseeded = seed(plan, {10: -4.5})
        self.assertIn(b'id="10" value="-4.5" persistable="0"', reseeded)
        self.assertIn(b'id="11" initialValueFormulaId="12" persistable="0"', reseeded)
        with self.assertRaises(ValueError):
            seed(plan, {10: -4.5, 11: 4.5})
        with self.assertRaises(ValueError):
            set_literal(model, replace(plan, literal={11: states[10]}).literal, _mark_for_capture)


class PairedContrast(unittest.TestCase):
    def setUp(self):
        self.base = {k: [2.0] * (SCENARIO_END + 1) for k in READOUTS}
        self.event = {k: list(v) for k, v in self.base.items()}
        for name in READOUTS:
            self.event[name][-1] += 0.125

    def test_matched_arms_measure_only_post_origin_differences(self):
        result = contrast(self.base, self.event)
        self.assertEqual(set(result), set(READOUTS))
        for value in result.values():
            self.assertTrue(value["origin_matched"])
            self.assertEqual(value["samples_with_numeric_difference"], 1)
            self.assertEqual(len(value["control_sha256"]), 64)

    def test_paired_contrast_refuses_wrong_origin_inert_branch_and_nonfinite_data(self):
        with self.assertRaises(ValueError):
            contrast(self.base, self.base)
        for index, wrong in ((0, 3.0), (-1, float("nan")), (-2, -1.0)):
            copy = {k: list(v) for k, v in self.event.items()}
            copy["glucose"][index] = wrong
            with self.subTest(index=index, wrong=wrong), self.assertRaises(ValueError):
                contrast(self.base, copy)

    def test_summary_is_signed_and_does_not_change_existing_contrast(self):
        before = contrast(self.base, self.event)
        summary = quantify(self.base, self.event)
        self.assertEqual(summary["sign"], "authored-minus-matched-no-input")
        self.assertEqual(summary["sample_unit"], "umol/L")
        for value in summary["readouts"].values():
            self.assertEqual(value["final"], {"minute": 350, "difference": 0.125})
            self.assertEqual(value["linear_grid_area"], {"above_zero": 0.0625,
                           "below_zero_magnitude": 0.0, "signed_net": 0.0625})
        self.assertEqual(before, contrast(self.base, self.event))
        with self.assertRaises(ValueError):
            paired_proof_wire(summary)

    def test_summary_is_cli_opt_in_and_exclusive_from_sealed_wire(self):
        args = ["run"]
        for name in ("model-reference", "parameter-table", "author-script", "runtime-archive"):
            args.extend(["--operator-" + name, "synthetic-path"])
        module = "run_gim_author_ogtt"
        for flag, paired, summary in (("--paired-reference", True, False),
                                       ("--paired-numerical-summary", True, True)):
            with patch("sys.argv", args + [flag]), patch(module + ".run", return_value={}) as run:
                with patch("sys.stdout"):
                    main()
                self.assertIs(run.call_args.args[2], paired)
                self.assertIs(run.call_args.kwargs["summary"], summary)
        with patch("sys.argv", args + ["--paired-numerical-summary", "--paired-proof-wire"]):
            with patch("sys.stderr"), self.assertRaises(SystemExit) as exc:
                main()
            self.assertEqual(exc.exception.code, 2)


if __name__ == "__main__":
    unittest.main()
