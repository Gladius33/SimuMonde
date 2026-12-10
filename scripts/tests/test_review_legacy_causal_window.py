"""Headless review of retained historical causal events, not state import."""
import copy
import hashlib
import json
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
SCRIPT = HERE.parent / "review-legacy-causal-window.py"


def document(sequence):
    world = runpy.run_path(str(HERE / "test_migrate_pinned_legacy_navigation.py"))["fixture"]()
    world.update(tickCount=5, time=28_820, causalSeq=sequence, supplyCause=0)
    world["causalEvents"] = [
        {"id": i, "t": 28_801, "kind": "road.opened", "parent": i - 1, "value": 10}
        for i in range(max(1, sequence - 127), sequence + 1)
    ]
    return world


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def review(path, previous=None, after=None, pin=None):
    cmd = [sys.executable, "-B", str(SCRIPT), str(path), "--source-sha256", pin or digest(path)]
    if previous is not None:
        cmd.extend(["--previous", str(previous), "--previous-sha256", digest(previous), "--after", str(after)])
    return subprocess.run(cmd, check=False, capture_output=True, timeout=20)


class LegacyCausalWindow(unittest.TestCase):
    def test_retained_causal_window_preserves_evicted_parents_and_refuses_malformed_input(self):
        with tempfile.TemporaryDirectory() as work:
            source = Path(work) / "frozen.json"
            good = document(140)
            source.write_text(json.dumps(good), encoding="utf-8")
            before = source.read_bytes()
            result = review(source)
            self.assertEqual(result.returncode, 0, result.stderr)
            report = json.loads(result.stdout)
            self.assertEqual((report["first_retained"], report["sequence"], report["retained"]), (13, 140, 128))
            self.assertEqual(report["events"][0]["parent"], 12)
            self.assertEqual(report["events"][0]["parent_scope"], "evicted")
            self.assertEqual(report["events"][1]["parent_scope"], "retained")
            self.assertFalse(report["side_effects_replayed"])
            self.assertEqual(source.read_bytes(), before)
            wrong_pin = review(source, pin="0" * 64)
            self.assertEqual((wrong_pin.returncode, wrong_pin.stdout), (2, b""))
            for edit in (
                lambda d: d["causalEvents"][0].update(parent=999),
                lambda d: d["causalEvents"][0].update(t=28_821),
                lambda d: d["causalEvents"][0].update(id=True),
                lambda d: d["causalEvents"][0].update(kind="unsupported.kind"),
                lambda d: d["causalEvents"].pop(0),
                lambda d: d.pop("supplyCause"),
            ):
                damaged = copy.deepcopy(good)
                edit(damaged)
                source.write_text(json.dumps(damaged), encoding="utf-8")
                denied = review(source)
                self.assertEqual((denied.returncode, denied.stdout), (2, b""))
            old = {k: v for k, v in good.items() if k not in ("causalSeq", "causalEvents", "supplyCause")}
            source.write_text(json.dumps(old), encoding="utf-8")
            report = json.loads(review(source).stdout)
            self.assertTrue(report["legacy_default"])
            self.assertEqual(report["events"], [])

    def test_comparison_requires_exact_shared_rows_and_a_gap_free_cursor(self):
        with tempfile.TemporaryDirectory() as work:
            old_path = Path(work) / "previous.json"
            current_path = Path(work) / "current.json"
            old, current = document(140), document(151)
            old_path.write_text(json.dumps(old), encoding="utf-8")
            current_path.write_text(json.dumps(current), encoding="utf-8")
            before = (digest(old_path), digest(current_path))
            result = review(current_path, old_path, 139)
            self.assertEqual(result.returncode, 0, result.stderr)
            report = json.loads(result.stdout)
            self.assertEqual(report["verified_overlap"], [24, 140])
            self.assertEqual([row["id"] for row in report["events"]], list(range(140, 152)))
            self.assertEqual((digest(old_path), digest(current_path)), before)
            for after in (22, 141):
                denied = review(current_path, old_path, after)
                self.assertEqual((denied.returncode, denied.stdout), (2, b""))
            # A change in the already consumed part is still a broken overlap.
            current["causalEvents"][0]["value"] = 11
            current_path.write_text(json.dumps(current), encoding="utf-8")
            changed = review(current_path, old_path, 140)
            self.assertEqual((changed.returncode, changed.stdout), (2, b""))
            current_path.write_text(json.dumps(document(280)), encoding="utf-8")
            gap = review(current_path, old_path, 140)
            self.assertEqual((gap.returncode, gap.stdout), (2, b""))
