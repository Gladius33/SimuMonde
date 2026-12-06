import unittest

from cardio_renal_restore_audit import (AUDIT, BOUNDARY, FIELDS, NATIVE, Case, contrast_builds,
                                       measure, measure_fresh, sampled_repair_gate)


CASE = Case((0.2, 0.1, 0.3), 1000, 4000, 0.125, (0, 500, 1000, 2000, 4000, 4500, 6000))


def trace(cut=None, change=None):
    rows = [[NATIVE if cut is None else AUDIT, "pulse-4.4.0", "4.4.0", "5e29e5b",
             "0.2", "0.1", "0.3", "1000", "4000", "0.125", "20", "7", BOUNDARY]]
    values = ["0.9", "83", "45", "4", "7", "83", "330", "-0", "0"]
    if cut is not None:
        rows[0].append(str(cut))
    for time in CASE.grid:
        tick = [str(time), str(100. + time / 1000), *values]
        rows.append(["observation", *tick])
        if time == cut:
            rows.append(["restore-checkpoint", str(cut), "82551"])
        if cut is not None and time >= cut:
            out = ["restored", *tick]
            if change and time == change[0]:
                out[3 + change[1]] = change[2]
            rows.append(out)
        if time in (1000, 4000):
            rows.append(["exercise", str(time), "0.125" if time == 1000 else "0", "accepted-by-model"])
    rows.append(["complete", "6000", BOUNDARY])
    return ("\n".join(map("\t".join, rows)) + "\n").encode()


class NativeRestoreAuditTest(unittest.TestCase):
    def test_restore_keeps_signal_mismatches_even_when_absolute_delta_is_zero(self):
        changed = measure(trace(), trace(2000, (2000, 7, "0")), CASE, 2000)
        self.assertEqual(changed["phase"], "active")
        self.assertFalse(changed["all_values_bit_identical"])
        self.assertEqual(changed["signals"][FIELDS[7]],
                         {"bit_mismatches": 1, "max_absolute_delta": 0.0, "first_mismatch_ms": 2000})
        after = measure(trace(), trace(4500, (6000, 3, "4.125")), CASE, 4500)
        self.assertEqual(after["phase"], "after")
        self.assertEqual(after["signals"][FIELDS[3]],
                         {"bit_mismatches": 1, "max_absolute_delta": 0.125, "first_mismatch_ms": 6000})
        self.assertTrue(measure(trace(), trace(500), CASE, 500)["all_values_bit_identical"])

    def test_restore_refuses_unmatched_reference_truncated_grid_and_unsafe_samples(self):
        invalid = (
            trace(2000).replace(b"observation\t0\t100.0\t0.9", b"observation\t0\t100.0\t0.8"),
            trace(2000).replace(b"restore-checkpoint\t2000\t82551", b"restore-checkpoint\t2000\t9999999"),
            trace(2000).replace(b"restored\t2000", b"restored\t2001"),
            trace(2000).replace(b"accepted-by-model", b"observed-efficacy"),
            trace(2000) + b"\n",
            trace(2000, (2000, 0, "NaN")),
            trace(2000, (2000, 3, "-0")),
        )
        for data in invalid:
            with self.subTest(data=data), self.assertRaises(ValueError):
                measure(trace(), data, CASE, 2000)
        for cut in (0, 1000, 3000, 4000, 6000):
            with self.subTest(cut=cut), self.assertRaises(ValueError):
                CASE.phase(cut)


    def test_candidate_repair_requires_unchanged_baseline_and_real_improvement(self):
        def evidence(value, baseline="same", case="first"):
            return {"input_sha256": case, "baseline_sha256": baseline,
                    "cuts": [measure(trace(), trace(2000, (2000, 3, value)), CASE, 2000)]}

        good, bad = evidence("4"), evidence("4.1")
        repaired = contrast_builds([bad], [good])
        self.assertEqual(repaired[0]["cuts"][0]["status"], "sampled-residuals-removed")
        self.assertTrue(sampled_repair_gate(repaired))
        for old, new in ((good, good), (good, bad), (bad, bad), (bad, evidence("4", "changed"))):
            with self.subTest(old=old, new=new):
                self.assertFalse(sampled_repair_gate(contrast_builds([old], [new])))
        with self.assertRaises(ValueError):
            contrast_builds([bad], [evidence("4", case="different")])


    def test_fresh_checkpoint_matches_clock_and_exact_future_command_schedule(self):
        rows = trace(2000).splitlines()
        head = rows[0].replace(AUDIT.encode(), b"simumonde-native-cardio-renal-fresh-resume-v1")
        fresh_rows = [head + b"\t82551",
                      *(row for row in rows[3:-1] if row.startswith(b"restored\t")
                        or row.startswith(b"exercise\t4000\t")), rows[-1]]
        actual = b"\n".join(fresh_rows) + b"\n"
        self.assertTrue(measure_fresh(trace(), actual, CASE, 2000, 82551)["all_values_bit_identical"])
        invalid = (
            actual.replace(b"restored\t2000\t102.0", b"restored\t2000\t102.00001"),
            actual.replace(b"\t82551\n", b"\t82552\n"),
            actual.replace(b"exercise\t4000\t0\taccepted-by-model\n", b""),
            actual.replace(b"complete", b"completed"),
        )
        for data in invalid:
            with self.subTest(data=data), self.assertRaises(ValueError):
                measure_fresh(trace(), data, CASE, 2000, 82551)


    def test_initial_handoff_refuses_legacy_headers_and_missing_first_command(self):
        rows = trace().splitlines()
        head = rows[0].replace(NATIVE.encode(), b"simumonde-native-cardio-renal-initial-resume-v1")
        restored = [row.replace(b"observation", b"restored", 1) for row in rows[1:]]
        actual = b"\n".join([head + b"\t0\t82551", *restored]) + b"\n"
        result = measure_fresh(trace(), actual, CASE, 0, 82551, initial=True)
        self.assertEqual(result["phase"], "initial")
        self.assertEqual(result["sampled_suffix_rows"], len(CASE.grid))
        self.assertTrue(result["all_values_bit_identical"])
        changed = actual.replace(b"restored\t0\t100.0\t0.9\t83\t45\t4",
                                 b"restored\t0\t100.0\t0.9\t83\t45\t4.125")
        result = measure_fresh(trace(), changed, CASE, 0, 82551, initial=True)
        self.assertEqual(result["signals"][FIELDS[3]],
                         {"bit_mismatches": 1, "max_absolute_delta": 0.125, "first_mismatch_ms": 0})
        for invalid in (
            actual.replace(b"initial-resume", b"fresh-resume"),
            actual.replace(b"exercise\t1000\t0.125\taccepted-by-model\n", b""),
        ):
            with self.assertRaises(ValueError):
                measure_fresh(trace(), invalid, CASE, 0, 82551, initial=True)
        with self.assertRaises(ValueError):
            measure_fresh(trace(), actual, CASE, 0, 82551)
        with self.assertRaises(ValueError):
            measure_fresh(trace(), actual, CASE, 500, 82551, initial=True)


if __name__ == "__main__":
    unittest.main()
