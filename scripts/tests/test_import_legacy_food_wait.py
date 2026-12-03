"""Process acceptance using private v0.4.126 serializer Central food waits."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "import-legacy-economy.py"


class FoodWaitImport(unittest.TestCase):
    def seed(self, source, out):
        return subprocess.run(
            [sys.executable, str(SCRIPT), str(source), "--engine",
             os.environ["SIMUMONDE_LEGACY_IMPORT_BIN"], "--seed-regional-town", str(out),
             "--fresh-local-counters", "--known-layout", "v0.4.126-central"],
            capture_output=True, timeout=10,
        )

    def test_strict_central_food_wait_only(self):
        actual = os.environ.get("SIMUMONDE_LEGACY_FOOD_WAIT_JSON")
        if not actual:
            self.skipTest("private active archive food-wait source was not supplied")
        contents = Path(actual).read_bytes()
        with tempfile.TemporaryDirectory() as temp:
            path, out = (Path(temp) / name for name in ("bad", "out"))
            accepted = self.seed(actual, out)
            self.assertEqual(accepted.returncode, 0, accepted.stderr)
            self.assertEqual(json.loads(accepted.stdout)["treasury"], 124)
            out.unlink()
            mutations = [
                lambda d: d.pop("serviceWaiting"),
                lambda d: d.update(serviceWaiting=[[4, 86395.25]]),  # nonfood channel
                lambda d: d.update(serviceWaiting=[[9, 86395.25]]),
                lambda d: d.update(serviceWaiting=[[5, 86395.25], [5, 86397]]),
                lambda d: d.update(serviceWaiting=[[5, 86400]]),
                lambda d: d.update(serviceWaiting=[[5, True]]),
                lambda d: d.update(serviceWaiting=[[5]]),
                lambda d: d["arrays"].update(activity=[0, 4, 0, 0]),
                lambda d: d["arrays"].update(x=[1500, 846, 1800, 1500],
                                            goalX=[1500, 846, 1800, 1500]),
                lambda d: d["arrays"].update(wallet=[0, 0, 0, 0]),
                lambda d: d.update(extraMarketAccounts=[
                    {"id": "market-east", "stock": 1, "price": 4, "cash": 10}
                ]),
            ]
            for i, change in enumerate(mutations):
                with self.subTest(case=i):
                    value = json.loads(contents)
                    change(value)
                    path.write_text(json.dumps(value), encoding="utf-8")
                    result = self.seed(path, out)
                    self.assertNotEqual(result.returncode, 0)
                    self.assertEqual(result.stdout, b"")
                    self.assertFalse(out.exists())
        self.assertEqual(Path(actual).read_bytes(), contents)


if __name__ == "__main__":
    unittest.main()
