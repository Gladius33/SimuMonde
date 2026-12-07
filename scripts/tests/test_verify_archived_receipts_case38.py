from pathlib import Path
import runpy
import tempfile
import unittest

PROOF = runpy.run_path(str(Path(__file__).resolve().parents[1] / "verify-archived-receipts-case38.py"))
PROJECTION = "\n".join(PROOF["PROJECTION"])
WITNESS = f"{PROOF['START']}\n{PROJECTION}\n{PROOF['END']}\n".encode()


class ArchivedReceiptCase38(unittest.TestCase):
    def test_exact_projection_and_native_harness_framing(self):
        parse = PROOF["parse_projection"]
        expected = (PROJECTION + "\n").encode()
        self.assertEqual(parse(WITNESS, plain=True), expected)
        self.assertEqual(parse(b"running 1 test\n" + WITNESS + b"test ... ok\n", plain=False), expected)

    def test_altered_invariants_or_framing_are_refused(self):
        parse = PROOF["parse_projection"]
        changes = (
            WITNESS.replace(b"state-restored\ttrue", b"state-restored\tfalse"),
            WITNESS.replace(b"same-key-applied\ttrue", b"same-key-applied\tfalse"),
            WITNESS.replace(b"result\t7", b"result\t0"),
            WITNESS.replace(b"result\t7", b"result\t7\nresult\t7"),
            WITNESS * 2,
            b"unexpected\n" + WITNESS,
            WITNESS + b" " * 32768,
        )
        for altered in changes:
            with self.subTest(altered=altered[:160]), self.assertRaises(ValueError):
                parse(altered, plain=True)

    def test_wrong_archive_is_refused_before_any_extraction(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            archive = root / "not-the-reference.zip"
            archive.write_bytes(b"not the pinned archive")
            target = root / "extract"
            target.mkdir()
            with self.assertRaisesRegex(ValueError, "does not match pinned"):
                PROOF["extract_pinned"](archive, target)
            self.assertEqual(list(target.iterdir()), [])
