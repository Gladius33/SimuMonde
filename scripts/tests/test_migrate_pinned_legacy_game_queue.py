"""Public process proof using the independently built native game queue executable."""
import hashlib
import json
import os
from pathlib import Path
import runpy
import subprocess
import stat
import sys
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
SCRIPT = HERE.parent / "migrate-pinned-legacy-game-queue.py"


def pin(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


@unittest.skipUnless(sys.platform.startswith("linux") and os.environ.get("SIMUMONDE_LEGACY_GAME_QUEUE_BIN"),
                     "actual standalone Linux native executable required")
class MigratePinnedGameQueue(unittest.TestCase):
    def test_pinned_source_and_native_copy_commit_only_verified_new_queue(self):
        support = runpy.run_path(str(HERE / "test_export_legacy_game_queue.py"))
        fixture = support["fixture"]
        binary = Path(os.environ["SIMUMONDE_LEGACY_GAME_QUEUE_BIN"]).resolve()
        expected_bin = pin(binary)
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, out = folder / "private-source.json", folder / "private-output.bin"
            raw = json.dumps(fixture([[4, 25.25], [0, 20]])).encode()
            source.write_bytes(raw)
            expected_source = pin(source)

            def migrate(output, source_pin=expected_source, native_pin=expected_bin):
                return subprocess.run(
                    [sys.executable, SCRIPT, source, output, "--source-sha256", source_pin,
                     "--native-bin", binary, "--native-sha256", native_pin],
                    capture_output=True, check=False, timeout=45,
                )

            for a, b in ((expected_source, "0" * 64), ("1" * 64, expected_bin)):
                failed = migrate(out, a, b)
                self.assertEqual(failed.returncode, 2, failed.stderr)
                self.assertEqual(failed.stdout, b"")
                for private in (source.name, out.name, expected_source, expected_bin):
                    self.assertNotIn(private.encode(), failed.stderr)
                self.assertFalse(out.exists())

            good = migrate(out)
            self.assertEqual(good.returncode, 0, good.stderr)
            checked = subprocess.check_output([binary, "status", out], timeout=10)
            self.assertEqual(good.stdout, checked)
            self.assertEqual(checked.splitlines(), [
                 b"scope\tlegacy-gameplay-service-queue", b"frontier\t25.25\t17\t3",
                 b"waiting\t0\t20", b"waiting\t2\t25.25",
            ])
            before = out.read_bytes()
            self.assertEqual(stat.S_IMODE(out.stat().st_mode), 0o600)
            self.assertEqual(migrate(source).returncode, 2)
            self.assertEqual(migrate(out).returncode, 2)
            self.assertEqual(out.read_bytes(), before)
            stage = folder / ".simumonde-stage-17-1"
            self.assertEqual(migrate(stage).returncode, 2)
            self.assertFalse(stage.exists())
            self.assertEqual(source.read_bytes(), raw)
            self.assertEqual(pin(binary), expected_bin)
            self.assertEqual(set(folder.iterdir()), {source, out})


    def test_paired_handoff_rejects_mixed_incomplete_and_untrusted_inputs_without_publication(self):
        support = runpy.run_path(str(HERE / "test_export_legacy_game_queue.py"))
        fixture = support["fixture"]
        binary = Path(os.environ["SIMUMONDE_LEGACY_GAME_QUEUE_BIN"]).resolve()
        expected_bin = pin(binary)
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, out = folder / "private-source.json", folder / "private-output.bin"
            journal = folder / "private-source.json.journal"
            pins = folder / "private-pins.json"
            source.write_bytes(json.dumps(fixture([[0, 20]])).encode())
            journal.write_bytes(b"")
            pins.write_bytes(b"{}")
            originals = {p: p.read_bytes() for p in (source, journal, pins)}
            bare = ("--source-sha256", pin(source))
            side = ("--legacy-journal", journal)
            trust = ("--capture-pins", pins)
            intent = ("--legacy-compaction-intent", folder / "private-source.json.compact")
            predecessor = ("--legacy-compaction-predecessor", folder / "retained-private.json")
            for args in (bare + side, bare + trust, trust, side, side + trust,
                         bare + intent, bare + predecessor, side + trust + predecessor,
                         side + intent):
                failed = subprocess.run(
                    [sys.executable, SCRIPT, source, out, "--native-bin", binary,
                     "--native-sha256", expected_bin, *args],
                    capture_output=True, check=False, timeout=30,
                )
                self.assertEqual(failed.returncode, 2, failed.stderr)
                self.assertEqual(failed.stdout, b"")
                for private in (journal.name, pins.name, expected_bin):
                    self.assertNotIn(private.encode(), failed.stderr)
                self.assertFalse(out.exists())
            self.assertEqual({p: p.read_bytes() for p in originals}, originals)
            self.assertEqual(set(folder.iterdir()), set(originals))
