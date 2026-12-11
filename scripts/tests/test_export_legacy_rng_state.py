import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]


class FrozenRng(unittest.TestCase):
    def test_exact_rng_state_only_from_pinned_canonical_world(self):
        fixture = json.loads((ROOT / "fixtures/legacy-clock-bare-v1.json").read_bytes())
        with tempfile.TemporaryDirectory() as work:
            frozen = Path(work) / "world.json"
            for value, expected in ((4294967295, b"4294967295"), (0, None),
                                    (True, None), (1.0, None), (4294967296, None)):
                frozen.write_text(json.dumps({**fixture, "seed": value}), encoding="utf-8")
                raw = frozen.read_bytes()
                pin = hashlib.sha256(raw).hexdigest()
                for selected_pin in (pin, "0" * 64):
                    result = subprocess.run(
                        [sys.executable, "-B", ROOT / "scripts/export-legacy-rng-state.py",
                         frozen, "--base-sha256", selected_pin],
                        capture_output=True, timeout=15, check=False,
                    )
                    receive = expected if selected_pin == pin else None
                    if receive is not None:
                        self.assertEqual(result.returncode, 0)
                        self.assertEqual(result.stdout.strip(), receive)
                    else:
                        self.assertEqual(result.returncode, 2)
                        self.assertEqual(result.stdout, b"")
                    self.assertEqual(frozen.read_bytes(), raw)

    def test_seed_review_changes_when_only_the_pinned_source_changes(self):
        fixture = json.loads((ROOT / "fixtures/legacy-clock-bare-v1.json").read_bytes())
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            frozen, plan = (folder / name for name in ("world.json", "steps.plan"))
            plan.write_bytes(b"draw 0 4294967295\n")
            plan_pin = hashlib.sha256(plan.read_bytes()).hexdigest()
            reports = []
            for salt in (0, 1):
                frozen.write_text(json.dumps({**fixture, "seed": 77, "custom": salt}), encoding="utf-8")
                pin = hashlib.sha256(frozen.read_bytes()).hexdigest()
                args = [sys.executable, "-B", ROOT / "scripts/seed-scenario-from-legacy-rng.py",
                        frozen, "--base-sha256", pin, "--plan", plan, "--tick-ms", "25", "--plan-sha256"]
                accepted = subprocess.run([*args, plan_pin], capture_output=True, timeout=15, check=True)
                bad = subprocess.run([*args, "0" * 64], capture_output=True, timeout=15)
                self.assertEqual((bad.returncode, bad.stdout), (2, b""))
                reports.append(accepted.stdout)
                self.assertEqual(json.loads(accepted.stdout)["projection"]["state"], 77)
                self.assertEqual({p.name for p in folder.iterdir()}, {"world.json", "steps.plan"})
            self.assertNotEqual(*reports)


if __name__ == "__main__":
    unittest.main()
