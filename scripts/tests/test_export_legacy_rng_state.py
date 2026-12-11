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


if __name__ == "__main__":
    unittest.main()
