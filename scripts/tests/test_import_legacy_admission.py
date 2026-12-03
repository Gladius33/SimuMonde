"""Process acceptance using private v0.4.126 serializer output with Central admissions."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "import-legacy-economy.py"


class AdmissionImport(unittest.TestCase):
    def seed(self, source, out):
        return subprocess.run(
            [sys.executable, str(SCRIPT), str(source), "--engine",
             os.environ["SIMUMONDE_LEGACY_IMPORT_BIN"], "--seed-regional-town", str(out),
             "--fresh-local-counters", "--known-layout", "v0.4.126-central"],
            capture_output=True, timeout=10,
        )

    def test_capacity_and_fifo_source_are_validated_without_output_on_error(self):
        actual = os.environ.get("SIMUMONDE_LEGACY_ADMISSION_JSON")
        if not actual:
            self.skipTest("private active archive admission source was not supplied")
        contents = Path(actual).read_bytes()
        with tempfile.TemporaryDirectory() as temp:
            path, out = (Path(temp) / name for name in ("bad", "out"))
            successful = self.seed(actual, out)
            self.assertEqual(successful.returncode, 0, successful.stderr)
            self.assertEqual(json.loads(successful.stdout)["central_capacity"], 1)
            out.unlink()
            mutations = [
                lambda d: d.update(admissionWaiting=[["farm", [[2, 86395.25]]]]),
                lambda d: d.update(admissionWaiting=[["market", [[2, 86395], [2, 86396]]]]),
                lambda d: d.update(admissionWaiting=[["market", [[4, 86395]]]]),
                lambda d: d.update(admissionWaiting=[["market", [[2, 86395, 86400]]]]),
                lambda d: d.update(admissionWaiting=[["market", [[2, 86395, 86394]]]]),
                lambda d: d.update(admissionWaiting=[["market", [[2, True]]]]),
                lambda d: d.update(admissionWaiting=[["market", [[2]]]]),
                lambda d: d.update(capacityOverrides=[["market", 0]],
                                   admissionWaiting=[["market", [[2, 86395]]]]),
                lambda d: d.update(capacityOverrides=[["market", 2**32]]),
                lambda d: d.update(capacityOverrides=[["market", 1], ["market", 2]]),
                lambda d: d.update(capacityOverrides=[["clinic", 1]]),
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
