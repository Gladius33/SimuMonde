"""Portable replay-kit packaging and receipt binding checks, no native dependency."""
from copy import deepcopy
import importlib.util
import json
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest

PARENT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("_sampled_replay_test", PARENT / "run-sampled-replay-kit.py")
runner = importlib.util.module_from_spec(spec)
spec.loader.exec_module(runner)
kit = runner.KIT
REV = "a" * 40
PRISTINE = "b" * 64
PATCH = "c" * 64
MATRIX = "d" * 64


def approved():
    return dict(pristine=Path("p"), candidate=Path("c"), data=Path("d"),
                pristine_sha256=PRISTINE, candidate_sha256=PATCH, candidate_layout="pinned-worktree")


def measured():
    cases = []
    for i, (n, cut) in enumerate(zip((12, 11, 9, 9, 9, 9), (10000, 20000, 3700, 12300, 19200, 21600), strict=True), 1):
        cases.append(dict(case_id=f"case-{i:02}", postcut_pairs=n, cut_ms=cut,
                          pristine_difference_observed=True, experimental_matches_same_process_samples=True,
                          experimental_matches_new_process_samples=True,
                          uninterrupted_samples_match_between_builds=True, legacy_difference_observed=True))
    return dict(scope="operator-authored-fictional-snapshot-matrix-only", matrix_sha256=MATRIX,
                candidate_source_layout="pinned-worktree", pristine_sha256=PRISTINE, candidate_sha256=PATCH,
                native_state_distributed=False, clinical_validation=False, general_replay_guarantee=False,
                compatibility=dict(legacy_exact_replay_supported=False, public_checkpoint_input_allowed=False,
                                   production_provider_changed=False, sampled_repair_demonstrated_for_every_case=True,
                                   observed_legacy_divergence_cases=6),
                observed_coverage=dict(cases=cases, pair_count=59, guarantees_other_checkpoints=False))


class ReplayKit(unittest.TestCase):
    def test_exact_replay_kit_contains_no_snapshot_or_vendor_artifact(self):
        with tempfile.TemporaryDirectory() as work:
            path = Path(work)/"replay.zip"
            files = {path: b"exact tracked source" for path in kit.helper_paths(False, with_replay=True)}
            files[kit.ARCHIVE] = b"stub archive"
            files[kit.MANIFEST] = kit.canonical(kit.metadata(files, REV, with_replay=True))
            raw = kit.encode(files)
            path.write_bytes(raw)
            for wrong in ({}, {"with_windkessel": True}, {"with_replay": True, "with_osp": True}):
                with self.assertRaises(ValueError):
                    kit.check_kit(path, kit.sha(raw), REV, **wrong)
            meta, parsed = kit.check_kit(path, kit.sha(raw), REV, with_replay=True)
            self.assertEqual(meta["schema"], kit.REPLAY_SCHEMA)
            self.assertEqual(parsed, files)
            self.assertIn(runner.MATRIX, parsed)
            self.assertIn(runner.WORKER, parsed)
            self.assertFalse(meta["includes_native_provider"])
            for unwanted in ("raw.checkpoint", "libPulse.so", "external/StandardMale.json"):
                bad = kit.encode(files | {unwanted: b"refused"})
                path.write_bytes(bad)
                with self.assertRaises(ValueError):
                    kit.check_kit(path, kit.sha(bad), REV, with_replay=True)

    def test_installed_replay_preflight_has_no_native_inputs(self):
        empty = dict.fromkeys(runner.NATIVE)
        runner.validate(SimpleNamespace(execute=False, **empty))
        runner.validate(SimpleNamespace(execute=True, **approved()))
        for value in (approved(), empty | {"data": Path("unexpected")}):
            with self.assertRaises(ValueError):
                runner.validate(SimpleNamespace(execute=False, **value))
        for value in (empty, approved() | {"data": None}, approved() | {"candidate_sha256": PRISTINE},
                      approved() | {"candidate_layout": "auto"}):
            with self.assertRaises(ValueError):
                runner.validate(SimpleNamespace(execute=True, **value))

    def test_installed_replay_receipt_rejects_scope_promotion_and_unbound_cases(self):
        args = SimpleNamespace(execute=True, **approved())
        raw = json.dumps(measured()).encode()
        self.assertEqual(runner.validate_receipt(raw, args, MATRIX)["sample_pairs"], 59)
        invalid = (
            measured() | {"matrix_sha256": PRISTINE},
            measured() | {"general_replay_guarantee": True},
            measured() | {"candidate_source_layout": "source-export"},
            measured() | {"candidate_sha256": PRISTINE},
        )
        changed = deepcopy(measured())
        changed["observed_coverage"]["cases"][1]["cut_ms"] += 20
        old_state = deepcopy(measured())
        old_state["compatibility"]["legacy_exact_replay_supported"] = True
        for bad in (*invalid, changed, old_state):
            with self.assertRaises(ValueError):
                runner.validate_receipt(json.dumps(bad).encode(), args, MATRIX)


if __name__ == "__main__":
    unittest.main()
