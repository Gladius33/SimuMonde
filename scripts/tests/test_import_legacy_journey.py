"""Process acceptance using private v0.4.126 serializer active Central journey."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "import-legacy-economy.py"


class JourneyImport(unittest.TestCase):
    def seed(self, source, out):
        return subprocess.run(
            [sys.executable, str(SCRIPT), str(source), "--engine",
             os.environ["SIMUMONDE_LEGACY_IMPORT_BIN"], "--seed-regional-town", str(out),
             "--fresh-local-counters", "--known-layout", "v0.4.126-central"],
            capture_output=True, timeout=10,
        )

    def test_strict_journey(self):
        actual = os.environ.get("SIMUMONDE_LEGACY_JOURNEY_JSON")
        if not actual:
            self.skipTest("private active archive journey source was not supplied")
        contents = Path(actual).read_bytes()
        with tempfile.TemporaryDirectory() as temp:
            path, out = (Path(temp) / name for name in ("bad", "out"))
            accepted = self.seed(actual, out)
            self.assertEqual(accepted.returncode, 0, accepted.stderr)
            self.assertEqual(json.loads(accepted.stdout)["treasury"], 124)
            out.unlink()
            def next_node(doc, value):
                doc["arrays"]["routeNodes"][13] = value

            mutations = [
                lambda d: d["arrays"]["routeCursor"].__setitem__(1, 4),
                lambda d: d["arrays"]["routeCount"].__setitem__(1, 13),
                lambda d: next_node(d, 1),  # repeated junction
                lambda d: next_node(d, 8),  # real node but no road from junction 1
                lambda d: next_node(d, 14),  # out-of-range junction
                lambda d: d.update(closedRoads=[20]),  # 1*14+6: remaining closed edge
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
