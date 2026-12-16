from pathlib import Path
from subprocess import CompletedProcess
import runpy
import tempfile
import unittest
from unittest.mock import patch

PROOF = runpy.run_path(str(Path(__file__).resolve().parents[1] / "verify-archived-crash-cases.py"))
TAP = ("TAP version 13\n" + "\n".join(f"ok {i} - {name}" for i, name in enumerate(PROOF["NAMES"], 1))
       + "\n1..3\n# tests 3\n# pass 3\n# fail 0\n# cancelled 0\n# skipped 0\n# todo 0\n").encode()


class ArchivedCrashCases(unittest.TestCase):
    def test_exact_historical_verdicts_only(self):
        self.assertEqual(PROOF["parse_tap"](TAP), PROOF["CASES"])
        for bad in (TAP.replace(b"ok 2 -", b"not ok 2 -"), TAP + b"Bail out!\n",
                    TAP.replace(b"checkpoint-synced", b"another-checkpoint"),
                    TAP.replace(b"intent-synced\n", b"intent-synced # SKIP\n"),
                    TAP.replace(b"# fail 0", b"# fail 1"), TAP + b"# fail 0\n",
                    TAP.replace(b"1..3\n", b"1..2\n"),
                    TAP + b"x" * PROOF["BOUND"]):
            with self.subTest(sample=bad[:100]), self.assertRaises(ValueError):
                PROOF["parse_tap"](bad)

    def test_wrong_archive_never_launches_the_historical_runtime(self):
        with tempfile.TemporaryDirectory() as work:
            source = Path(work) / "unexpected.zip"
            source.write_bytes(b"not the retained archive")
            with patch("subprocess.run", side_effect=AssertionError("runtime launched early")) as run:
                with self.assertRaises(ValueError):
                    PROOF["verify"](source)
                run.assert_not_called()

    def test_selected_saved_lock_cases_cannot_be_substituted_by_compaction_cases(self):
        names = PROOF["LOCK_NAMES"]
        lock_tap = TAP
        for old, new in zip(PROOF["NAMES"], names):
            lock_tap = lock_tap.replace(old.encode(), new.encode())
        self.assertEqual(PROOF["parse_tap"](lock_tap, save_lock=True), PROOF["SAVE_LOCK_CASES"])
        for bad in (TAP, lock_tap.replace(names[1].encode(), b"different saved state"),
                    lock_tap.replace(b"# skipped 0", b"# skipped 1")):
            with self.assertRaises(ValueError):
                PROOF["parse_tap"](bad, save_lock=True)

    def test_native_lock_witness_requires_one_exact_success(self):
        name = PROOF["NATIVE_LOCK_CASE"].encode()
        raw = (b"\nrunning 1 test\ntest " + name + b" ... ok\n\n"
               b"test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out; finished in 0.02s\n\n")
        PROOF["observed_native_lock"](raw)
        for bad in (raw.replace(name, b"other_test"), raw.replace(b"1 passed", b"0 passed"),
                    raw.replace(b"... ok", b"... ignored"), raw + b"test extra ... ok\n"):
            with self.assertRaises(ValueError):
                PROOF["observed_native_lock"](bad)


    def test_native_clean_release_is_required_separately_from_killed_writer(self):
        def completed(name):
            raw = (f"running 1 test\ntest {name} ... ok\n"
                   "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; "
                   "3 filtered out; finished in 0.02s\n").encode()
            return CompletedProcess([], 0, stdout=raw, stderr=b"")

        original = {"passed_original_reference_cases": PROOF["SAVE_LOCK_CASES"],
                    "native_equivalence_tested": False, "world_state_migrated": False}
        killed = PROOF["NATIVE_LOCK_CASE"]
        clean = PROOF["NATIVE_CLEAN_LOCK_CASE"]
        with patch("subprocess.run", side_effect=[completed(killed), completed(killed)]):
            with self.assertRaises(ValueError):
                PROOF["add_native_lock_witness"](original, Path("/usr/bin/cargo"))
        with patch("subprocess.run", side_effect=[completed(killed), completed(clean)]) as run:
            report = PROOF["add_native_lock_witness"](original, Path("/usr/bin/cargo"))
            self.assertEqual([call.args[0][-3] for call in run.call_args_list], [killed, clean])
            self.assertEqual(report["native_clean_exit_witness"], clean)
            self.assertFalse(report["native_equivalence_tested"])
            self.assertFalse(report["world_state_migrated"])
        with patch("subprocess.run", side_effect=AssertionError("runtime launched early")) as run:
            with self.assertRaises(ValueError):
                PROOF["add_native_lock_witness"]({}, Path("/usr/bin/cargo"))
            run.assert_not_called()
